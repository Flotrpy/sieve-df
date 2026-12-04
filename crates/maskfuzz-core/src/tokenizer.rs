//! Load the vocabulary (token id -> raw bytes) from a Hugging Face `tokenizer.json`.
//! Only the vocabulary is needed: MaskFuzz never encodes text, it walks token ids.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;

use crate::TokenId;

/// A vocabulary with the raw byte string of every token.
#[derive(Clone, Debug)]
pub struct Tokenizer {
    /// Display name (usually the file stem), used in result tables.
    pub name: String,
    /// Raw bytes of every token id. Holes in the id space are empty.
    pub tokens: Vec<Vec<u8>>,
    /// Tokens flagged `special` in `added_tokens` (never part of generated text).
    pub special: Vec<bool>,
    /// End-of-sequence token used as the "output finished" signal.
    pub eos: TokenId,
    /// File the vocabulary was loaded from (`None` for the synthetic vocabulary).
    pub source: Option<std::path::PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Level {
    ByteLevel,
    ByteFallback,
}

/// GPT-2 style reversible byte <-> unicode table.
fn unicode_to_byte() -> HashMap<char, u8> {
    let mut map = HashMap::new();
    let mut next = 0x100u32;
    for b in 0..=255u8 {
        let c = b as char;
        if matches!(c, '!'..='~' | '\u{A1}'..='\u{AC}' | '\u{AE}'..='\u{FF}') {
            map.insert(c, b);
        } else {
            map.insert(char::from_u32(next).unwrap(), b);
            next += 1;
        }
    }
    map
}

fn detect_level(j: &Value) -> Result<Level> {
    let dec = &j["decoder"];
    match dec["type"].as_str() {
        Some("ByteLevel") => return Ok(Level::ByteLevel),
        Some("Sequence") => {
            if let Some(ds) = dec["decoders"].as_array() {
                if ds.iter().any(|d| d["type"].as_str() == Some("ByteFallback")) {
                    return Ok(Level::ByteFallback);
                }
                if ds.iter().any(|d| d["type"].as_str() == Some("ByteLevel")) {
                    return Ok(Level::ByteLevel);
                }
            }
        }
        _ => {}
    }
    // Some tokenizers only declare the pre-tokenizer.
    if j["pre_tokenizer"].to_string().contains("ByteLevel") {
        return Ok(Level::ByteLevel);
    }
    bail!("unsupported tokenizer decoder: {}", dec["type"])
}

fn decode_byte_level(tok: &str, table: &HashMap<char, u8>) -> Option<Vec<u8>> {
    tok.chars().map(|c| table.get(&c).copied()).collect()
}

fn decode_byte_fallback(tok: &str) -> Vec<u8> {
    // `<0xNN>` tokens are single raw bytes.
    if tok.len() == 6 && tok.starts_with("<0x") && tok.ends_with('>') {
        if let Ok(b) = u8::from_str_radix(&tok[3..5], 16) {
            return vec![b];
        }
    }
    tok.replace('\u{2581}', " ").into_bytes()
}

impl Tokenizer {
    /// Load from a `tokenizer.json` file.
    pub fn from_file(path: impl AsRef<Path>, eos_override: Option<&str>) -> Result<Self> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "tokenizer".into());
        let mut t = Self::from_json_str(&name, &text, eos_override)?;
        t.source = Some(path.to_path_buf());
        Ok(t)
    }

    pub fn from_json_str(name: &str, text: &str, eos_override: Option<&str>) -> Result<Self> {
        let j: Value = serde_json::from_str(text).context("parsing tokenizer.json")?;
        let level = detect_level(&j)?;
        let table = unicode_to_byte();

        let vocab = j["model"]["vocab"].as_object().ok_or_else(|| anyhow!("model.vocab missing"))?;
        let added = j["added_tokens"].as_array().cloned().unwrap_or_default();

        let mut size = vocab.values().filter_map(|v| v.as_u64()).max().map_or(0, |m| m as usize + 1);
        for a in &added {
            if let Some(id) = a["id"].as_u64() {
                size = size.max(id as usize + 1);
            }
        }
        let mut tokens = vec![Vec::new(); size];
        let mut special = vec![true; size]; // holes are unusable, hence "special"
        for (tok, id) in vocab {
            let id = id.as_u64().ok_or_else(|| anyhow!("non-integer id for {tok:?}"))? as usize;
            let bytes = match level {
                Level::ByteLevel => {
                    decode_byte_level(tok, &table).ok_or_else(|| anyhow!("token {tok:?} is not byte-level"))?
                }
                Level::ByteFallback => decode_byte_fallback(tok),
            };
            tokens[id] = bytes;
            special[id] = false;
        }
        let mut by_content: HashMap<String, TokenId> = HashMap::new();
        for a in &added {
            let id = a["id"].as_u64().ok_or_else(|| anyhow!("added token without id"))? as usize;
            let content = a["content"].as_str().ok_or_else(|| anyhow!("added token without content"))?;
            tokens[id] = content.as_bytes().to_vec();
            special[id] = a["special"].as_bool().unwrap_or(false);
            by_content.insert(content.to_string(), id as TokenId);
        }

        let eos = match eos_override {
            Some(s) => {
                if let Some(id) = by_content.get(s) {
                    *id
                } else if let Some(id) = vocab.get(s).and_then(|v| v.as_u64()) {
                    id as TokenId
                } else if let Some(id) = s.parse::<TokenId>().ok().filter(|i| (*i as usize) < size) {
                    id
                } else {
                    bail!("eos token {s:?} not found");
                }
            }
            None => Self::guess_eos(&by_content)
                .ok_or_else(|| anyhow!("could not detect an EOS token; pass one explicitly"))?,
        };
        special[eos as usize] = true;
        Ok(Self { name: name.to_string(), tokens, special, eos, source: None })
    }

    fn guess_eos(by_content: &HashMap<String, TokenId>) -> Option<TokenId> {
        ["<|endoftext|>", "</s>", "<|end_of_text|>", "<|eot_id|>", "<|im_end|>", "<eos>"]
            .iter()
            .find_map(|n| by_content.get(*n).copied())
    }

    /// Small built-in vocabulary: all 256 single bytes plus common JSON multi-byte
    /// tokens, with `<eos>` last. Needs no download, so it suits tests and CI.
    pub fn synthetic() -> Self {
        const MULTI: &[&str] = &[
            "\":",
            "\",",
            "\"}",
            "{\"",
            "[\"",
            "\"]",
            "},{\"",
            "},",
            "],",
            ":\"",
            " \"",
            " {",
            " [",
            "\": ",
            "\", \"",
            "true",
            "false",
            "null",
            " true",
            " false",
            " null",
            "  ",
            "\n  ",
            "\\n",
            "\\\"",
            "\\u",
            "00",
            "0.",
            "-1",
            "123",
            "name",
            "id",
            "type",
            "value",
            "\u{e9}",
            "\u{4e2d}\u{6587}",
        ];
        let mut tokens: Vec<Vec<u8>> = (0..=255u8).map(|b| vec![b]).collect();
        let mut special = vec![false; 256];
        for m in MULTI {
            tokens.push(m.as_bytes().to_vec());
            special.push(false);
        }
        let eos = tokens.len() as TokenId;
        tokens.push(b"<eos>".to_vec());
        special.push(true);
        Self { name: "synthetic".into(), tokens, special, eos, source: None }
    }

    /// Id of the first non-special token whose bytes equal `bytes`.
    pub fn find_token(&self, bytes: &[u8]) -> Option<TokenId> {
        self.tokens.iter().position(|t| t == bytes).filter(|i| !self.special[*i]).map(|i| i as TokenId)
    }

    pub fn vocab_size(&self) -> usize {
        self.tokens.len()
    }

    /// Bytes of a token, or `None` for special / unused ids.
    pub fn text_bytes(&self, id: TokenId) -> Option<&[u8]> {
        let i = id as usize;
        if i < self.tokens.len() && !self.special[i] && !self.tokens[i].is_empty() {
            Some(&self.tokens[i])
        } else {
            None
        }
    }

    /// Lossy display form of a token for reports (`"` stays `"`, bytes escaped).
    pub fn display(&self, id: TokenId) -> String {
        match self.tokens.get(id as usize) {
            Some(b) if id == self.eos => format!("<eos:{}>", String::from_utf8_lossy(b)),
            Some(b) => format!("{:?}", String::from_utf8_lossy(b)),
            None => format!("<oob:{id}>"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINY_BYTE_LEVEL: &str = r#"{
      "added_tokens": [
        {"id": 5, "content": "<|endoftext|>", "special": true},
        {"id": 6, "content": "<tool>", "special": false}
      ],
      "decoder": {"type": "ByteLevel"},
      "model": {"vocab": {"a": 0, "Ġa": 1, "\"": 2, "Ċ": 3, "Ã©": 4}}
    }"#;

    #[test]
    fn byte_level_roundtrip() {
        let t = Tokenizer::from_json_str("tiny", TINY_BYTE_LEVEL, None).unwrap();
        assert_eq!(t.vocab_size(), 7);
        assert_eq!(t.tokens[1], b" a");
        assert_eq!(t.tokens[3], b"\n");
        assert_eq!(t.tokens[4], "é".as_bytes());
        assert_eq!(t.eos, 5);
        assert!(t.special[5] && !t.special[6]);
        assert_eq!(t.text_bytes(2), Some(&b"\""[..]));
        assert_eq!(t.text_bytes(5), None);
    }

    #[test]
    fn eos_override_by_content_and_id() {
        let t = Tokenizer::from_json_str("tiny", TINY_BYTE_LEVEL, Some("<tool>")).unwrap();
        assert_eq!(t.eos, 6);
        let t = Tokenizer::from_json_str("tiny", TINY_BYTE_LEVEL, Some("2")).unwrap();
        assert_eq!(t.eos, 2);
        assert!(Tokenizer::from_json_str("tiny", TINY_BYTE_LEVEL, Some("nope")).is_err());
    }

    #[test]
    fn byte_fallback_tokens() {
        let j = r#"{
          "added_tokens": [{"id": 0, "content": "</s>", "special": true}],
          "decoder": {"type": "Sequence", "decoders": [{"type": "Replace"}, {"type": "ByteFallback"}]},
          "model": {"vocab": {"</s>": 0, "<0x0A>": 1, "▁the": 2}}
        }"#;
        let t = Tokenizer::from_json_str("sp", j, None).unwrap();
        assert_eq!(t.tokens[1], b"\n");
        assert_eq!(t.tokens[2], b" the");
        assert_eq!(t.eos, 0);
    }

    #[test]
    fn synthetic_vocab_is_well_formed() {
        let t = Tokenizer::synthetic();
        assert_eq!(t.tokens[b'"' as usize], b"\"");
        assert!(t.text_bytes(t.eos).is_none());
        assert!(t.tokens.iter().any(|b| b == b"},{\""));
        assert_eq!(t.special.iter().filter(|s| **s).count(), 1);
    }

    #[test]
    fn find_token_by_bytes() {
        let t = Tokenizer::synthetic();
        assert_eq!(t.find_token(b"\":"), t.tokens.iter().position(|b| b == b"\":").map(|i| i as TokenId));
        assert_eq!(t.find_token(b"<eos>"), None);
        assert_eq!(t.find_token(b"no such token"), None);
    }

    #[test]
    fn unsupported_decoder_is_an_error() {
        let j = r#"{"decoder": {"type": "WordPiece"}, "model": {"vocab": {}}}"#;
        assert!(Tokenizer::from_json_str("wp", j, None).is_err());
    }

    /// Runs only when `scripts/fetch_tokenizer.sh` has been executed.
    #[test]
    fn real_qwen_tokenizer_if_present() {
        let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/tokenizers/qwen2.5.json");
        if !std::path::Path::new(p).exists() {
            eprintln!("skipping: {p} not found");
            return;
        }
        let t = Tokenizer::from_file(p, None).unwrap();
        assert!(t.vocab_size() > 150_000);
        assert!(t.tokens.iter().any(|b| b == b"\":"));
        assert!(t.tokens.iter().any(|b| b == b" the"));
        assert_eq!(t.tokens[t.eos as usize], b"<|endoftext|>");
    }
}
