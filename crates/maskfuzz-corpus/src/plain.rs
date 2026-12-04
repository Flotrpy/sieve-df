//! Plain schema files: one JSON Schema per `*.json` file, directories scanned recursively.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::SchemaItem;

pub(crate) fn json_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if path.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(path)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            json_files(&e.path(), out)?;
        }
    } else if path.extension().is_some_and(|e| e == "json") {
        out.push(path.to_path_buf());
    }
    Ok(())
}

pub fn load(path: &Path) -> Result<Vec<SchemaItem>> {
    let mut files = Vec::new();
    json_files(path, &mut files).with_context(|| format!("scanning {}", path.display()))?;
    files
        .into_iter()
        .map(|f| {
            let text = std::fs::read_to_string(&f).with_context(|| format!("reading {}", f.display()))?;
            let schema = serde_json::from_str(&text).with_context(|| format!("parsing {}", f.display()))?;
            let name = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            Ok(SchemaItem::new("file", name, schema))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_files_recursively_in_name_order() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        std::fs::write(d.path().join("b.json"), r#"{"type":"string"}"#).unwrap();
        std::fs::write(d.path().join("a.json"), r#"{"type":"integer"}"#).unwrap();
        std::fs::write(d.path().join("sub/c.json"), r#"{"type":"null"}"#).unwrap();
        std::fs::write(d.path().join("notes.txt"), "ignored").unwrap();
        let items = load(d.path()).unwrap();
        assert_eq!(items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["a", "b", "c"]);
    }

    #[test]
    fn bad_json_names_the_file() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("bad.json"), "{").unwrap();
        let e = format!("{:#}", load(d.path()).unwrap_err());
        assert!(e.contains("bad.json"), "{e}");
    }
}
