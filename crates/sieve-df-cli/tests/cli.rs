use std::path::PathBuf;
use std::process::Command;

fn examples() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/schemas")
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sieve-df-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn run_on_examples_with_synthetic_vocab() {
    let out = tmp("run");
    let o = Command::new(env!("CARGO_BIN_EXE_sieve-df"))
        .args(["run", "--walks", "3", "--schemas"])
        .arg(examples())
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(stdout.contains("llguidance") && stdout.contains("outlines-core"), "{stdout}");
    assert!(out.join("findings.jsonl").exists());
}

#[test]
fn unknown_engine_fails_with_a_clear_message() {
    let o = Command::new(env!("CARGO_BIN_EXE_sieve-df"))
        .args(["run", "--engines", "nope", "--schemas"])
        .arg(examples())
        .arg("--out")
        .arg(tmp("bad"))
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("unknown engine"));
}

#[test]
fn replay_reproduces_findings_from_run() {
    // The synthetic vocabulary reliably triggers outlines-core's unescaped-key bug.
    let out = tmp("replay");
    let bin = env!("CARGO_BIN_EXE_sieve-df");
    let run = Command::new(bin)
        .args(["run", "--engines", "outlines-core", "--walks", "40", "--schemas"])
        .arg(examples().join("escaped_keys.json"))
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(run.status.success());
    let jsonl = out.join("findings.jsonl");
    assert!(std::fs::metadata(&jsonl).unwrap().len() > 0, "expected at least one finding");
    let rp = Command::new(bin).arg("replay").arg(&jsonl).output().unwrap();
    let text = String::from_utf8_lossy(&rp.stdout);
    assert!(rp.status.success());
    assert!(text.contains("REPRODUCED") && text.contains("0 not reproduced"), "{text}");
}

#[test]
fn run_builtin_seeds_and_mutants() {
    let out = tmp("builtin");
    let o = Command::new(env!("CARGO_BIN_EXE_sieve-df"))
        .args([
            "run",
            "--builtin",
            "--mutants",
            "1",
            "--walks",
            "1",
            "--engines",
            "llguidance",
            "--mode",
            "single",
            "--out",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let err = String::from_utf8_lossy(&o.stderr);
    // 6 example files + 11 MCP tools = 17 seeds, doubled by one mutant each.
    assert!(err.contains("34 schemas selected"), "{err}");
}

#[test]
fn run_without_any_schema_source_fails() {
    let o = Command::new(env!("CARGO_BIN_EXE_sieve-df")).args(["run", "--out"]).arg(tmp("none")).output().unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("no schemas selected"));
}

#[test]
fn run_shrink_report_pipeline() {
    let bin = env!("CARGO_BIN_EXE_sieve-df");
    let dir = tmp("pipeline");
    let (run_out, min_out, rep_out) = (dir.join("run"), dir.join("min"), dir.join("report"));
    let run = Command::new(bin)
        .args(["run", "--engines", "outlines-core", "--mode", "single", "--walks", "40", "--schemas"])
        .arg(examples().join("escaped_keys.json"))
        .arg("--out")
        .arg(&run_out)
        .output()
        .unwrap();
    assert!(run.status.success());
    assert!(run_out.join("stats.json").exists());

    let shrink = Command::new(bin)
        .arg("shrink")
        .arg(run_out.join("findings.jsonl"))
        .arg("--out")
        .arg(&min_out)
        .output()
        .unwrap();
    assert!(shrink.status.success(), "{}", String::from_utf8_lossy(&shrink.stderr));
    let minimized = std::fs::read_to_string(min_out.join("minimized.jsonl")).unwrap();
    assert!(!minimized.trim().is_empty());
    // The unescaped-key bug minimizes to a single property whose name needs escaping.
    let first: serde_json::Value = serde_json::from_str(minimized.lines().next().unwrap()).unwrap();
    assert!(first["finding"]["schema"].to_string().len() < 120, "{first}");

    let report = Command::new(bin)
        .args(["report", "--minimized"])
        .arg(min_out.join("minimized.jsonl"))
        .arg("--stats")
        .arg(run_out.join("stats.json"))
        .arg("--out")
        .arg(&rep_out)
        .output()
        .unwrap();
    assert!(report.status.success(), "{}", String::from_utf8_lossy(&report.stderr));
    let index = std::fs::read_to_string(rep_out.join("index.md")).unwrap();
    assert!(index.contains("outlines-core") && index.contains("distinct bugs"), "{index}");
    let issues: Vec<_> = std::fs::read_dir(rep_out.join("issues")).unwrap().filter_map(|e| e.ok()).collect();
    assert!(issues.iter().any(|e| e.path().extension().is_some_and(|x| x == "md")));
    // The finding file next to each draft replays.
    let json = issues.iter().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "json")).unwrap();
    let rp = Command::new(bin).arg("replay").arg(json).output().unwrap();
    assert!(String::from_utf8_lossy(&rp.stdout).contains("1 reproduced"), "{}", String::from_utf8_lossy(&rp.stdout));
}

#[test]
fn bench_reports_latency_for_each_engine() {
    let json = tmp("bench").with_extension("json");
    let o = Command::new(env!("CARGO_BIN_EXE_sieve-df"))
        .args(["bench", "--builtin", "--limit", "6", "--steps", "8", "--json"])
        .arg(&json)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("llguidance") && out.contains("mask p50"), "{out}");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
    assert!(v["llguidance"]["mask_us_p50"].as_f64().unwrap() > 0.0);
}

#[test]
fn replay_expect_gates_the_exit_code() {
    let out = tmp("expect");
    let bin = env!("CARGO_BIN_EXE_sieve-df");
    let run = Command::new(bin)
        .args(["run", "--engines", "outlines-core", "--walks", "40", "--schemas"])
        .arg(examples().join("escaped_keys.json"))
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(run.status.success());
    let jsonl = out.join("findings.jsonl");
    // The bug is present, so "reproduced" passes and "fixed" fails.
    let ok = Command::new(bin).args(["replay", "--expect", "reproduced"]).arg(&jsonl).output().unwrap();
    assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
    let bad = Command::new(bin).args(["replay", "--expect", "fixed"]).arg(&jsonl).output().unwrap();
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("still reproduce"));
}

#[test]
fn run_fail_on_findings_exits_nonzero_only_when_something_was_found() {
    let bin = env!("CARGO_BIN_EXE_sieve-df");
    let buggy = Command::new(bin)
        .args(["run", "--engines", "outlines-core", "--walks", "40", "--fail-on-findings", "--schemas"])
        .arg(examples().join("escaped_keys.json"))
        .arg("--out")
        .arg(tmp("gate-bad"))
        .output()
        .unwrap();
    assert!(!buggy.status.success());
    assert!(String::from_utf8_lossy(&buggy.stderr).contains("unique finding"));
    // Without the flag the same run still exits 0.
    let plain = Command::new(bin)
        .args(["run", "--engines", "outlines-core", "--walks", "40", "--schemas"])
        .arg(examples().join("escaped_keys.json"))
        .arg("--out")
        .arg(tmp("gate-plain"))
        .output()
        .unwrap();
    assert!(plain.status.success());
}
