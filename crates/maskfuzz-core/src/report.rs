//! Human-facing output: upstream issue drafts and the engine x feature x tokenizer table.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::features::schema_features;
use crate::finding::DisagreementVerdict;
use crate::minimize::Minimized;
use crate::stats::RunStats;
use crate::{FindingKind, TokenId, Tokenizer};

/// Escape for use inside a markdown inline-code span.
fn code(s: &str) -> String {
    let shown: String = s.escape_debug().collect();
    if shown.contains('`') {
        format!("`` {shown} ``")
    } else {
        format!("`{shown}`")
    }
}

fn token_text(tok: &Tokenizer, t: TokenId) -> String {
    tok.display(t)
}

/// Short one-line title for an issue.
pub fn issue_title(m: &Minimized, tok: &Tokenizer) -> String {
    let f = &m.finding;
    let after =
        if f.path_text.is_empty() { "at the start".to_string() } else { format!("after {}", code(&f.path_text)) };
    match &f.kind {
        FindingKind::Contradiction { token_text: t, .. } => {
            format!("{}: mask allows token {} {after}, but feeding it fails", f.engine, code(t))
        }
        FindingKind::DeadEnd { token: Some(_), token_text: t } => {
            format!("{}: token {} {after} leads to a dead end (empty mask, not finished)", f.engine, code(t))
        }
        FindingKind::DeadEnd { token: None, .. } => format!("{}: empty mask at the start of generation", f.engine),
        FindingKind::Crash { phase, .. } => format!("{}: panic during {phase}", f.engine),
        FindingKind::Hang { phase, .. } => format!("{}: {phase} does not terminate in reasonable time", f.engine),
        FindingKind::InvalidOutput { .. } => format!("{}: EOS allowed for output that violates the schema", f.engine),
        FindingKind::Disagreement { token, verdict: DisagreementVerdict::BlockerTooStrict, .. } => {
            format!(
                "{}: mask blocks token {} {after} although a valid document exists",
                f.engine,
                code(&token_text(tok, *token))
            )
        }
        FindingKind::Disagreement { token, verdict: DisagreementVerdict::AllowerTooLoose, .. } => {
            format!(
                "{}: mask allows token {} {after} but no valid document can follow",
                f.engine,
                code(&token_text(tok, *token))
            )
        }
    }
}

fn what_and_why(m: &Minimized, tok: &Tokenizer) -> String {
    let f = &m.finding;
    match &f.kind {
        FindingKind::Contradiction { token_text: t, error, .. } => format!(
            "The token mask computed for the state reached by the path below advertises token {}, but feeding that token to the engine is rejected.\n\nEngine error: `{}`",
            code(t),
            error.escape_debug()
        ),
        FindingKind::DeadEnd { token_text: t, .. } => format!(
            "Token {} is allowed by the mask and accepted by the engine, but the state it leads to has an empty mask and cannot finish, so generation cannot continue.",
            code(t)
        ),
        FindingKind::Crash { phase, message } => {
            format!("The engine panics while handling `{phase}`.\n\nPanic message: `{}`", message.escape_debug())
        }
        FindingKind::Hang { phase, message } => format!(
            "`{phase}` for this schema did not finish within the time limit used by MaskFuzz.\n\nDetail: {}",
            message.escape_debug()
        ),
        FindingKind::InvalidOutput { output, reason } => format!(
            "After the token path below the engine's mask allows EOS, so the output {} counts as complete. It is not a valid instance of the schema (checked with jsonschema-rs): {}",
            code(output),
            reason.escape_debug()
        ),
        FindingKind::Disagreement { token, token_text: t, allowed_by, blocked_by, verdict, evidence, witness_path } => {
            let who = format!("allowed by {}, blocked by {}", allowed_by.join(", "), blocked_by.join(", "));
            match verdict {
                DisagreementVerdict::BlockerTooStrict => {
                    let witness: Vec<String> = witness_path.iter().map(|t| token_text(tok, *t)).collect();
                    format!(
                        "Token {} (id {token}) is {who}. A valid document passing through that token exists, so the blocking engine is too strict.\n\nValid witness document: {}\n\nWitness token path: {}",
                        code(t),
                        code(evidence),
                        witness.join(" ")
                    )
                }
                DisagreementVerdict::AllowerTooLoose => format!(
                    "Token {} (id {token}) is {who}. No valid document could be produced through that token, so the allowing engine is too loose.\n\nEvidence: {}",
                    code(t),
                    evidence.escape_debug()
                ),
            }
        }
    }
}

/// Markdown issue draft ready to paste upstream.
pub fn issue_markdown(m: &Minimized, tok: &Tokenizer, engine_version: &str, replay_file: &str) -> String {
    let f = &m.finding;
    let mut s = String::new();
    let _ = writeln!(s, "# {}\n", issue_title(m, tok));
    let _ = writeln!(
        s,
        "Found with [MaskFuzz](https://github.com/Flotrpy/sieve-df), a differential fuzzer for structured-output engines. Engine under test: `{engine_version}`; tokenizer: `{}`.\n",
        f.tokenizer
    );
    let _ = writeln!(s, "## What happens\n\n{}\n", what_and_why(m, tok));
    let _ = writeln!(
        s,
        "## Minimal schema\n\n```json\n{}\n```\n",
        serde_json::to_string_pretty(&f.schema).unwrap_or_default()
    );
    if f.path.is_empty() {
        let _ = writeln!(s, "## Token path\n\nEmpty: the behaviour occurs at the very start of generation.\n");
    } else {
        let _ = writeln!(
            s,
            "## Token path\n\nTokens fed before the behaviour occurs ({} of {} originally):\n",
            f.path.len(),
            m.original_path_len
        );
        let _ = writeln!(s, "| # | token id | text |\n|---|---------:|------|");
        for (i, t) in f.path.iter().enumerate() {
            let _ = writeln!(s, "| {} | {t} | {} |", i + 1, code(&token_text(tok, *t)));
        }
        let _ = writeln!(s, "\nConcatenated: {}\n", code(&f.path_text));
    }
    let _ = writeln!(s, "## Reproduce\n");
    let _ = writeln!(s, "```bash\nmaskfuzz replay {replay_file} --tokenizer {}\n```\n", f.tokenizer);
    let _ = writeln!(
        s,
        "The case was reduced from {} tokens / {} schema bytes by {} accepted reductions; {} raw finding(s) collapsed into this report.",
        m.original_path_len, m.original_schema_bytes, m.reductions, m.occurrences
    );
    s
}

/// One filesystem-safe slug per bug.
pub fn slug(m: &Minimized) -> String {
    let kind = m.finding.kind.label();
    let feats: Vec<&str> = schema_features(&m.finding.schema).into_iter().take(2).collect();
    let mut s = format!("{}-{}-{}", m.finding.engine, kind, feats.join("-"));
    s.retain(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    s
}

/// Engine x feature matrix for one or more tokenizers.
#[derive(Debug, Default)]
pub struct ResultsTable {
    /// Column keys: `engine@tokenizer`.
    pub columns: Vec<String>,
    /// feature -> column -> (distinct bugs, schemas tested if known)
    pub rows: BTreeMap<String, BTreeMap<String, (usize, Option<usize>)>>,
    /// Total distinct bugs per column.
    pub totals: BTreeMap<String, usize>,
}

/// Build the table: bugs are bucketed by the features of their *minimized* schema; the
/// denominators come from `stats` (one entry per tokenizer run).
pub fn results_table(bugs: &[Minimized], stats: &[RunStats]) -> ResultsTable {
    let mut t = ResultsTable::default();
    let mut cols = BTreeSet::new();
    for s in stats {
        for e in s.engines.keys() {
            cols.insert(format!("{e}@{}", s.tokenizer));
        }
    }
    for b in bugs {
        cols.insert(format!("{}@{}", b.finding.engine, b.finding.tokenizer));
    }
    t.columns = cols.into_iter().collect();
    for b in bugs {
        let col = format!("{}@{}", b.finding.engine, b.finding.tokenizer);
        *t.totals.entry(col.clone()).or_default() += 1;
        let feats = schema_features(&b.finding.schema);
        let feats: Vec<String> =
            if feats.is_empty() { vec!["(none)".to_string()] } else { feats.iter().map(|f| f.to_string()).collect() };
        for f in feats {
            t.rows.entry(f).or_default().entry(col.clone()).or_insert((0, None)).0 += 1;
        }
    }
    for s in stats {
        for (e, es) in &s.engines {
            let col = format!("{e}@{}", s.tokenizer);
            for (feature, c) in &es.by_feature {
                t.rows.entry(feature.clone()).or_default().entry(col.clone()).or_insert((0, None)).1 = Some(c.tested);
            }
        }
    }
    t
}

impl ResultsTable {
    pub fn to_markdown(&self) -> String {
        let mut s = String::from("| feature |");
        for c in &self.columns {
            let _ = write!(s, " {c} |");
        }
        s.push_str("\n|---|");
        for _ in &self.columns {
            s.push_str("---:|");
        }
        s.push('\n');
        for (feature, cells) in &self.rows {
            let _ = write!(s, "| {feature} |");
            for c in &self.columns {
                match cells.get(c) {
                    Some((b, Some(n))) => {
                        let _ = write!(s, " {b} / {n} |");
                    }
                    Some((b, None)) => {
                        let _ = write!(s, " {b} |");
                    }
                    None => s.push_str(" . |"),
                }
            }
            s.push('\n');
        }
        let _ = write!(s, "| **distinct bugs** |");
        for c in &self.columns {
            let _ = write!(s, " **{}** |", self.totals.get(c).copied().unwrap_or(0));
        }
        s.push('\n');
        s
    }

    pub fn to_csv(&self) -> String {
        let mut s = String::from("feature");
        for c in &self.columns {
            let _ = write!(s, ",{c}_bugs,{c}_tested");
        }
        s.push('\n');
        for (feature, cells) in &self.rows {
            s.push_str(feature);
            for c in &self.columns {
                match cells.get(c) {
                    Some((b, n)) => {
                        let _ = write!(s, ",{b},{}", n.map(|x| x.to_string()).unwrap_or_default());
                    }
                    None => s.push_str(",0,"),
                }
            }
            s.push('\n');
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::RunStats;
    use crate::Finding;
    use serde_json::json;

    fn bug(engine: &str, schema: serde_json::Value, path: &[TokenId], kind: FindingKind) -> Minimized {
        let tok = Tokenizer::synthetic();
        Minimized {
            finding: Finding::new(engine, &tok, &schema, path, kind),
            original_path_len: 9,
            original_schema_bytes: 120,
            checks: 40,
            reductions: 7,
            occurrences: 3,
        }
    }

    #[test]
    fn issue_for_a_strictness_disagreement() {
        let tok = Tokenizer::synthetic();
        let d7 = b'7' as u32;
        let m = bug(
            "strict",
            json!({"type": "integer"}),
            &[],
            FindingKind::Disagreement {
                token: d7,
                token_text: "\"7\"".into(),
                allowed_by: vec!["good".into()],
                blocked_by: vec!["strict".into()],
                verdict: DisagreementVerdict::BlockerTooStrict,
                evidence: "7".into(),
                witness_path: vec![d7],
            },
        );
        let md = issue_markdown(&m, &tok, "strict 1.2.3", "bug.json");
        assert!(md.starts_with("# strict: mask blocks token"), "{md}");
        assert!(md.contains("although a valid document exists"));
        assert!(md.contains("```json\n{\n  \"type\": \"integer\"\n}\n```"));
        assert!(md.contains("Engine under test: `strict 1.2.3`"));
        assert!(md.contains("maskfuzz replay bug.json --tokenizer synthetic"));
        assert!(md.contains("3 raw finding(s)"));
        assert!(md.contains("allowed by good, blocked by strict"));
    }

    #[test]
    fn issue_with_path_table_and_backticks() {
        let tok = Tokenizer::synthetic();
        let m = bug(
            "e",
            json!({"type": "string"}),
            &[b'`' as u32, b'"' as u32],
            FindingKind::Contradiction { token: 5, token_text: "\"`\"".into(), error: "boom".into() },
        );
        let md = issue_markdown(&m, &tok, "e 1", "x.json");
        assert!(md.contains("| 1 | 96 |"), "{md}");
        assert!(md.contains("Concatenated:"));
        assert!(md.contains("`` "), "backticks need a double-backtick code span");
    }

    #[test]
    fn titles_cover_every_kind() {
        let tok = Tokenizer::synthetic();
        let kinds = vec![
            FindingKind::DeadEnd { token: Some(1), token_text: "x".into() },
            FindingKind::DeadEnd { token: None, token_text: String::new() },
            FindingKind::Crash { phase: "mask".into(), message: "m".into() },
            FindingKind::Hang { phase: "compile".into(), message: "m".into() },
            FindingKind::InvalidOutput { output: "x".into(), reason: "r".into() },
        ];
        for k in kinds {
            let t = issue_title(&bug("e", json!({}), &[], k), &tok);
            assert!(t.starts_with("e: "), "{t}");
        }
    }

    #[test]
    fn results_table_buckets_by_minimized_features() {
        let mut stats = RunStats::new("synthetic", 0);
        stats.record_schema("outlines-core", &json!({"type": "string", "pattern": "^a"}));
        stats.record_schema("outlines-core", &json!({"type": "string", "pattern": "^b"}));
        stats.record_schema("llguidance", &json!({"type": "string", "pattern": "^a"}));
        let bugs = vec![
            bug(
                "outlines-core",
                json!({"type": "string", "pattern": "^a"}),
                &[],
                FindingKind::DeadEnd { token: None, token_text: String::new() },
            ),
            bug(
                "outlines-core",
                json!({"properties": {"a\"b": {}}}),
                &[],
                FindingKind::DeadEnd { token: None, token_text: String::new() },
            ),
        ];
        let t = results_table(&bugs, &[stats]);
        assert_eq!(t.columns, vec!["llguidance@synthetic", "outlines-core@synthetic"]);
        assert_eq!(t.rows["pattern"]["outlines-core@synthetic"], (1, Some(2)));
        assert_eq!(t.rows["pattern"]["llguidance@synthetic"], (0, Some(1)));
        assert_eq!(t.rows["escaped_keys"]["outlines-core@synthetic"], (1, None));
        assert_eq!(t.totals["outlines-core@synthetic"], 2);
        let md = t.to_markdown();
        assert!(md.contains("| pattern | 0 / 1 | 1 / 2 |"), "{md}");
        assert!(md.contains("| escaped_keys | . | 1 |"));
        assert!(md.contains("**distinct bugs**"));
        let csv = t.to_csv();
        assert!(csv.starts_with("feature,llguidance@synthetic_bugs,llguidance@synthetic_tested,"));
    }

    #[test]
    fn slugs_are_filesystem_safe() {
        let m = bug(
            "outlines-core",
            json!({"properties": {"a/b": {}}}),
            &[],
            FindingKind::Hang { phase: "compile".into(), message: String::new() },
        );
        let s = slug(&m);
        assert!(s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'), "{s}");
        assert!(s.starts_with("outlines-core-hang"));
    }
}
