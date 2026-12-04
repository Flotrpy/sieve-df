//! Seed schemas compiled into the binary: the bundled examples, so fuzz targets and
//! `--builtin` runs work without any download.

use crate::{mcp, SchemaItem};

const FILES: &[(&str, &str)] = &[
    ("person", include_str!("../../../examples/schemas/person.json")),
    ("tags", include_str!("../../../examples/schemas/tags.json")),
    ("enum_unicode", include_str!("../../../examples/schemas/enum_unicode.json")),
    ("nested_anyof", include_str!("../../../examples/schemas/nested_anyof.json")),
    ("escaped_keys", include_str!("../../../examples/schemas/escaped_keys.json")),
    ("recursive_tree", include_str!("../../../examples/schemas/recursive_tree.json")),
];

const MCP_FILES: &[(&str, &str)] = &[
    ("filesystem", include_str!("../../../examples/mcp/filesystem.json")),
    ("github", include_str!("../../../examples/mcp/github.json")),
    ("misc", include_str!("../../../examples/mcp/misc.json")),
];

/// All bundled seed schemas, in a stable order.
pub fn seeds() -> Vec<SchemaItem> {
    let mut out: Vec<SchemaItem> = FILES
        .iter()
        .map(|(name, text)| {
            SchemaItem::new("builtin", *name, serde_json::from_str(text).expect("bundled schema is valid JSON"))
        })
        .collect();
    for (stem, text) in MCP_FILES {
        let doc = serde_json::from_str(text).expect("bundled MCP file is valid JSON");
        for (tool, schema) in mcp::from_document(&doc) {
            out.push(SchemaItem::new("builtin", format!("{stem}/{tool}"), schema));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_are_stable_and_non_trivial() {
        let a = seeds();
        assert_eq!(a, seeds());
        assert!(a.len() >= 16);
        assert!(a.iter().all(|s| s.schema.is_object()));
        assert!(a.iter().any(|s| s.name == "github/create_issue"));
    }
}
