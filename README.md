# MaskFuzz

Coverage-guided differential fuzzer for LLM structured-output engines.

At every decoding step MaskFuzz checks whether an engine's token mask allows
exactly the right tokens for a JSON Schema. It needs no model weights, only an
ungated `tokenizer.json`.

## Status

Early work in progress. Implemented so far:

- tokenizer loading (byte-level and byte-fallback `tokenizer.json`) plus a built-in synthetic vocabulary
- engine adapters for `llguidance` and `outlines-core` (linked as Rust crates)
- boundary-weighted random token walks
- oracles: contradiction (mask allows a token the engine rejects), dead end (an allowed token leads to an empty non-final mask), crash (engine panics, isolated and reported), invalid output (EOS allowed but jsonschema-rs says the document is invalid)
- completion search that tries to finish an output and validates it with jsonschema-rs
- `maskfuzz run` writes `findings.jsonl`; `maskfuzz replay` re-checks saved findings

## Quick start

```bash
scripts/fetch_tokenizer.sh                 # optional: downloads a Qwen tokenizer.json
cargo run --release -p maskfuzz -- run \
  --tokenizer data/tokenizers/qwen2.5.json \
  --schemas examples/schemas --walks 20
```

Without `--tokenizer` the built-in synthetic vocabulary is used.

## License

MIT
