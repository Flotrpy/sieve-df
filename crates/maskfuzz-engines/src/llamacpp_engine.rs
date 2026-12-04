//! llama.cpp's grammar sampler through llama-cpp-python (optional engine).
//!
//! llama.cpp builds grammar samplers from a model vocabulary and MaskFuzz has no model
//! weights, so a vocab-only GGUF is generated from the tokenizer's `tokenizer.json` with
//! `bridge/make_vocab_gguf.py` (needs the `gguf` pip package) and cached in the temp dir.

use std::path::PathBuf;
use std::process::Command;

use anyhow::{bail, Context, Result};
use maskfuzz_core::{TokenId, Tokenizer};
use serde_json::json;

use crate::pybridge::{python_path, PyEngine, PySpec};

const BRIDGE: &str = include_str!("../bridge/llamacpp_bridge.py");
const MAKE_GGUF: &str = include_str!("../bridge/make_vocab_gguf.py");

/// Special tokens llama.cpp treats as "end of generation" for common model families.
const EOG_NAMES: &[&str] =
    &["<|im_end|>", "<|endoftext|>", "<|eot_id|>", "<|end_of_text|>", "</s>", "<eos>", "<|end|>", "<|eom_id|>"];

fn vocab_gguf_path(tok: &Tokenizer, source: &std::path::Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (source, tok.vocab_size(), tok.eos).hash(&mut h);
    std::env::temp_dir().join(format!("maskfuzz-vocab-{:016x}.gguf", h.finish()))
}

pub fn new(tok: &Tokenizer) -> Result<PyEngine> {
    let Some(source) = &tok.source else {
        bail!(
            "the llama.cpp engine needs a real tokenizer.json (the synthetic vocabulary cannot be converted to GGUF)"
        );
    };
    let gguf = vocab_gguf_path(tok, source);
    if !gguf.exists() {
        let out = Command::new(python_path())
            .args(["-c", MAKE_GGUF])
            .arg(source)
            .arg(&gguf)
            .arg(tok.eos.to_string())
            .output()
            .context("starting python to write the vocab GGUF")?;
        if !out.status.success() {
            bail!("writing the vocab GGUF failed (pip install gguf?): {}", String::from_utf8_lossy(&out.stderr).trim());
        }
    }
    let fold_into_eos: Vec<TokenId> = (0..tok.vocab_size() as TokenId)
        .filter(|id| *id != tok.eos && tok.special[*id as usize])
        .filter(|id| EOG_NAMES.iter().any(|n| tok.tokens[*id as usize] == n.as_bytes()))
        .collect();
    PyEngine::new(PySpec {
        name: "llama.cpp",
        script: BRIDGE,
        init: json!({"op": "init", "gguf": gguf}),
        vocab_size: tok.vocab_size(),
        eos: tok.eos,
        fold_into_eos,
    })
}
