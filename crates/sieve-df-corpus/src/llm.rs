//! Optional LLM-assisted mutator using a *local* Ollama server. Off by default: nothing in
//! sieve-df talks to a model unless `--llm-mutants` is passed. No hosted API is ever used.

use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use sieve_df_core::validate::Reference;

#[derive(Clone, Debug)]
pub struct OllamaConfig {
    /// Base URL of the local server.
    pub url: String,
    /// Model name as known to the local Ollama (for example `qwen2.5:0.5b`).
    pub model: String,
    pub timeout: Duration,
}

impl OllamaConfig {
    pub fn new(model: &str) -> Self {
        Self { url: "http://127.0.0.1:11434".into(), model: model.into(), timeout: Duration::from_secs(60) }
    }
}

const PROMPT: &str = "You are helping to test JSON Schema support in structured-output engines. \
Rewrite the JSON Schema below into a variation that is still valid JSON Schema (draft 2020-12) but adds \
ONE tricky feature, chosen from: nested anyOf/oneOf, $ref recursion via $defs, a regex pattern, an enum with \
unicode strings, property names that need JSON escaping (quotes, backslashes, newlines), numeric bounds, \
array length bounds. Reply with the JSON Schema only, no commentary.\n\nSchema:\n";

/// Pull the first JSON object out of a model reply (models like to wrap it in prose or fences).
pub fn extract_json_object(reply: &str) -> Option<Value> {
    let start = reply.find('{')?;
    let mut depth = 0usize;
    let (mut in_str, mut esc) = (false, false);
    for (i, c) in reply[start..].char_indices() {
        if in_str {
            match (esc, c) {
                (true, _) => esc = false,
                (false, '\\') => esc = true,
                (false, '"') => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return serde_json::from_str(&reply[start..start + i + 1]).ok();
                }
            }
            _ => {}
        }
    }
    None
}

/// Ask the local model for a variation of `schema`. The result must be a JSON object that
/// jsonschema-rs can compile, otherwise it is rejected.
pub fn mutate_with_llm(cfg: &OllamaConfig, schema: &Value) -> Result<Value> {
    let body = json!({
        "model": cfg.model,
        "prompt": format!("{PROMPT}{}", serde_json::to_string_pretty(schema)?),
        "stream": false,
        "format": "json",
        "options": {"temperature": 0.8}
    });
    let agent = ureq::AgentBuilder::new().timeout(cfg.timeout).build();
    let resp: Value = agent
        .post(&format!("{}/api/generate", cfg.url.trim_end_matches('/')))
        .send_json(body)
        .with_context(|| format!("is an Ollama server running at {}?", cfg.url))?
        .into_json()?;
    let text = resp["response"].as_str().ok_or_else(|| anyhow!("Ollama reply has no `response` field"))?;
    let Some(out) = extract_json_object(text) else { bail!("model reply contains no JSON object") };
    if !Reference::new(&out).usable() {
        bail!("model produced a schema jsonschema-rs cannot compile");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn extracts_objects_from_chatty_replies() {
        let v =
            extract_json_object("Sure!\n```json\n{\"type\":\"string\",\"pattern\":\"^}\\\"{$\"}\n```\nDone").unwrap();
        assert_eq!(v["type"], "string");
        assert_eq!(v["pattern"], "^}\"{$");
        assert!(extract_json_object("no braces").is_none());
        assert!(extract_json_object("{ unterminated").is_none());
    }

    /// One-shot HTTP server answering a single request with `body`.
    fn serve_once(body: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let _ = s.read(&mut buf);
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            s.write_all(resp.as_bytes()).unwrap();
        });
        format!("http://{addr}")
    }

    #[test]
    fn talks_to_a_local_server_and_validates_the_answer() {
        let reply =
            json!({"response": "Here you go: {\"type\":\"object\",\"properties\":{\"a\\\"b\":{\"type\":\"string\"}}}"});
        let mut cfg = OllamaConfig::new("test-model");
        cfg.url = serve_once(reply.to_string());
        let out = mutate_with_llm(&cfg, &json!({"type": "object"})).unwrap();
        assert!(out["properties"]["a\"b"].is_object());
    }

    #[test]
    fn rejects_uncompilable_schemas_and_missing_servers() {
        let mut cfg = OllamaConfig::new("m");
        cfg.url = serve_once(json!({"response": "{\"type\": 12}"}).to_string());
        assert!(format!("{:#}", mutate_with_llm(&cfg, &json!({})).unwrap_err()).contains("cannot compile"));
        let mut dead = OllamaConfig::new("m");
        dead.url = "http://127.0.0.1:9".into();
        dead.timeout = Duration::from_secs(2);
        assert!(format!("{:#}", mutate_with_llm(&dead, &json!({})).unwrap_err()).contains("Ollama"));
    }
}
