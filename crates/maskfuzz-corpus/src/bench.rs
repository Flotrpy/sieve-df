//! JSONSchemaBench subsets converted by `scripts/fetch_corpora.sh`: one JSON object
//! `{"id": ..., "schema": {...}}` per line.

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::SchemaItem;

pub fn load_file(path: &Path) -> Result<Vec<SchemaItem>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let set = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).with_context(|| format!("{}:{}", path.display(), n + 1))?;
        let id = v.get("id").and_then(|i| i.as_str()).map(str::to_string).unwrap_or_else(|| n.to_string());
        if let Some(schema) = v.get("schema").filter(|s| s.is_object()) {
            out.push(SchemaItem::new("bench", format!("{set}/{id}"), schema.clone()));
        }
    }
    Ok(out)
}

/// Load every `*.jsonl` under `dir`, or only the named subsets when `subsets` is non-empty.
pub fn load(dir: &Path, subsets: &[String]) -> Result<Vec<SchemaItem>> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .filter(|p| {
            subsets.is_empty()
                || p.file_stem().is_some_and(|s| subsets.iter().any(|x| s.to_string_lossy() == x.as_str()))
        })
        .collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        out.extend(load_file(&f)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_selected_subsets() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("A.jsonl"),
            "{\"id\":\"x\",\"schema\":{\"type\":\"string\"}}\n\n{\"id\":\"y\",\"schema\":true}\n",
        )
        .unwrap();
        std::fs::write(d.path().join("B.jsonl"), "{\"id\":\"z\",\"schema\":{}}\n").unwrap();
        let all = load(d.path(), &[]).unwrap();
        assert_eq!(all.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["A/x", "B/z"]);
        let only_b = load(d.path(), &["B".to_string()]).unwrap();
        assert_eq!(only_b.len(), 1);
        assert_eq!(only_b[0].label(), "bench/B/z");
    }
}
