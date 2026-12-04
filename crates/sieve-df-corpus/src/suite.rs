//! The official JSON Schema Test Suite: `tests/<draft>/<keyword>.json` files, each an array
//! of `{description, schema, tests: [...]}` groups. Only the schemas are used.

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::SchemaItem;

pub const DEFAULT_DRAFTS: &[&str] = &["draft2020-12"];

pub fn load(root: &Path, drafts: &[&str]) -> Result<Vec<SchemaItem>> {
    let mut out = Vec::new();
    for draft in drafts {
        let dir = root.join("tests").join(draft);
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .with_context(|| format!("reading {}", dir.display()))?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        files.sort();
        for f in files {
            let text = std::fs::read_to_string(&f)?;
            let groups: Vec<Value> = serde_json::from_str(&text).with_context(|| format!("parsing {}", f.display()))?;
            let stem = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            for (i, g) in groups.iter().enumerate() {
                if let Some(schema) = g.get("schema").filter(|s| s.is_object()) {
                    out.push(SchemaItem::new("suite", format!("{draft}/{stem}#{i}"), schema.clone()));
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_groups_and_skips_boolean_schemas() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("tests/draft2020-12");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("type.json"),
            r#"[{"description":"int","schema":{"type":"integer"},"tests":[]},
                {"description":"bool","schema":true,"tests":[]},
                {"description":"str","schema":{"type":"string"},"tests":[]}]"#,
        )
        .unwrap();
        let items = load(d.path(), DEFAULT_DRAFTS).unwrap();
        assert_eq!(
            items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            vec!["draft2020-12/type#0", "draft2020-12/type#2"]
        );
    }

    #[test]
    fn missing_draft_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        assert!(load(d.path(), &["draft2020-12"]).is_err());
    }

    #[test]
    fn real_suite_if_present() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/corpora/json-schema-test-suite");
        if !root.exists() {
            return;
        }
        assert!(load(&root, DEFAULT_DRAFTS).unwrap().len() > 300);
    }
}
