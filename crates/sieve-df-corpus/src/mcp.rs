//! MCP tool definitions: `{"tools": [...]}` (a `tools/list` result), a bare array of tools,
//! or a single tool. The input schema is read from `inputSchema` (MCP), `input_schema`
//! (Anthropic API) or `parameters` (OpenAI functions).

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::plain::json_files;
use crate::SchemaItem;

fn tool_schema(tool: &Value) -> Option<(String, Value)> {
    let name = tool.get("name")?.as_str()?.to_string();
    let schema = ["inputSchema", "input_schema", "parameters"].iter().find_map(|k| tool.get(*k))?;
    schema.is_object().then(|| (name, schema.clone()))
}

/// Tool schemas contained in one parsed document.
pub fn from_document(doc: &Value) -> Vec<(String, Value)> {
    if let Some(tools) = doc.get("tools").and_then(|t| t.as_array()) {
        tools.iter().filter_map(tool_schema).collect()
    } else if let Some(arr) = doc.as_array() {
        arr.iter().filter_map(tool_schema).collect()
    } else {
        tool_schema(doc).into_iter().collect()
    }
}

pub fn load(path: &Path) -> Result<Vec<SchemaItem>> {
    let mut files = Vec::new();
    json_files(path, &mut files)?;
    let mut out = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(&f).with_context(|| format!("reading {}", f.display()))?;
        let doc: Value = serde_json::from_str(&text).with_context(|| format!("parsing {}", f.display()))?;
        let stem = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        for (name, schema) in from_document(&doc) {
            out.push(SchemaItem::new("mcp", format!("{stem}/{name}"), schema));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn understands_the_three_field_spellings() {
        let doc = json!({"tools": [
            {"name": "a", "inputSchema": {"type": "object"}},
            {"name": "b", "input_schema": {"type": "object"}},
            {"name": "c", "parameters": {"type": "object"}},
            {"name": "d"},
            {"name": "e", "inputSchema": true}
        ]});
        let names: Vec<_> = from_document(&doc).into_iter().map(|t| t.0).collect();
        assert_eq!(names, vec!["a", "b", "c"]);
    }

    #[test]
    fn bare_array_and_single_tool() {
        assert_eq!(from_document(&json!([{"name": "x", "inputSchema": {}}])).len(), 1);
        assert_eq!(from_document(&json!({"name": "x", "inputSchema": {}})).len(), 1);
        assert!(from_document(&json!({"nothing": 1})).is_empty());
    }

    #[test]
    fn bundled_samples_load() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/mcp");
        let items = load(&dir).unwrap();
        assert!(items.len() >= 10);
        assert!(items.iter().any(|i| i.name == "filesystem/read_file"));
    }
}
