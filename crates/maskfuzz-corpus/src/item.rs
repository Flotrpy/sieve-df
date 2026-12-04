use serde_json::Value;

/// A named schema together with where it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct SchemaItem {
    /// Corpus label (`suite`, `bench`, `mcp`, `file`, `mutant`).
    pub source: String,
    /// Unique-ish name within the corpus.
    pub name: String,
    pub schema: Value,
}

impl SchemaItem {
    pub fn new(source: &str, name: impl Into<String>, schema: Value) -> Self {
        Self { source: source.to_string(), name: name.into(), schema }
    }

    /// `source/name`, used in reports.
    pub fn label(&self) -> String {
        format!("{}/{}", self.source, self.name)
    }
}
