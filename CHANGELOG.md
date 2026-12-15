# Changelog

## 0.1.0 — 2026-12-15

- Tokenizer loading from `tokenizer.json` (byte-level and byte-fallback) and a built-in synthetic vocabulary.
- Engines: llguidance and outlines-core (linked), XGrammar (JSON-lines subprocess bridge).
- Optional llama.cpp grammar-sampler engine (llama-cpp-python bridge, vocab-only GGUF built from tokenizer.json).
- Optional local Ollama schema mutator (`--llm-mutants`, off by default).
- Boundary-weighted random token walks with contradiction, dead-end, validity, crash and hang oracles.
- Differential walks with arbitration by completion search and jsonschema-rs validation.
- Schema inputs: JSON Schema Test Suite, JSONSchemaBench, MCP tool definitions, bundled examples; schema mutator.
- cargo-fuzz targets with coverage feedback from the linked engines.
- Shrinker (schema reduction + ddmin on the token path), markdown issue drafts, engine x feature x tokenizer table.
- CLI: `run`, `replay`, `shrink`, `report`, `bench`.
- CI gates: `run --fail-on-findings` and `replay --expect reproduced|fixed` set the exit code.
- Release workflow: tagged releases attach Linux, macOS and Windows binaries with SHA-256 files (untested on macOS and Windows until the first tag).
