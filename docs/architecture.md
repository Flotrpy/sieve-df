# Architecture

sieve-df checks, at every decoding step, whether a structured-output engine's token mask
allows exactly the right tokens for a JSON Schema. It needs no model: it loads only a
`tokenizer.json` and walks token ids.

```
 schema corpora ──► mutator ──► schema ──┐
 (suite, bench, MCP, examples)           │
                                         ▼
 tokenizer.json ──► Tokenizer ──► walks (single / differential) ──► oracles ──► findings
                                         │                                         │
                                  engines (Engine/Session)                  shrinker ──► issue drafts
                                  llguidance · outlines-core · xgrammar            └──► results table
```

## Crates

| Crate | Role |
|---|---|
| `sieve-df-core` | Everything engine-independent: `Tokenizer`, `TokenSet`, the `Engine`/`Session` traits, walks, oracles, completion search, shrinker, reports |
| `sieve-df-engines` | Adapters: `llguidance` and `outlines-core` (linked), XGrammar (Python subprocess bridge), registry |
| `sieve-df-corpus` | Schema loaders (JSON Schema Test Suite, JSONSchemaBench, MCP tools, files), built-in seeds, mutator |
| `sieve-df` (cli) | `run`, `replay`, `shrink`, `report` |
| `fuzz/` | cargo-fuzz targets (separate workspace, nightly) |

## The engine abstraction

```rust
trait Engine  { fn compile(&self, schema: &Value) -> Result<Box<dyn Session>, EngineError>; ... }
trait Session { fn mask(&mut self) -> Result<TokenSet, EngineError>;
                fn feed(&mut self, t: TokenId) -> Result<(), FeedError>;
                fn fork(&self) -> Result<Box<dyn Session>, EngineError>; }
```

A mask is a bitset over the vocabulary. By convention the EOS token is in the mask exactly
when the engine considers the output complete. `fork` gives cheap independent copies so a
walk can probe tokens without disturbing itself.

`Guarded` wraps an engine so a panic becomes `EngineError::Panic` / `FeedError::panic`.

## Tokenizer

`Tokenizer::from_file` reads a Hugging Face `tokenizer.json` (byte-level and byte-fallback
decoders) into raw bytes per token id; `Tokenizer::synthetic()` is a built-in vocabulary of
all 256 bytes plus common JSON multi-byte tokens, used by tests, CI and fuzz targets.
`boundary.rs` classifies tokens (quote fused with structure such as `":` or `"},{"`,
leading-space tokens, escapes, non-ASCII, ...) and turns the classes into sampling weights, so
random walks spend their budget where mask bugs cluster.

## Walks and oracles

**Single-engine walk** (`walk.rs`): compile, then repeat { compute mask, pick a boundary-
weighted token, feed it }. Per step it also probes extra allowed tokens on forks.

| Oracle | Finding | Meaning |
|---|---|---|
| contradiction | `contradiction` | the mask allows a token the engine then rejects |
| dead end | `dead_end` | an allowed token leads to an empty, non-final mask |
| validity | `invalid_output` | EOS allowed but jsonschema-rs says the document is invalid (also checked on a completion of truncated walks) |
| crash | `crash` | the engine panicked (phase: compile / mask / feed / fork) |
| hang | `hang` | compile exceeded its limit (outlines-core DFA explosion) |

**Differential walk** (`diff.rs`): all engines follow one path. Where masks differ on a
token, the dispute is arbitrated: fork an allowing engine, feed the token and search for a
completion (`completion.rs`), then validate with jsonschema-rs.

- a valid finish exists, so the **blocking engine is too strict** (`too_strict`), with the valid document as witness;
- otherwise the **allowing engine is too loose** (`too_loose`).

Disputes about insignificant whitespace are skipped by default (`jsonlex.rs`): how much
whitespace an engine tolerates is policy, not a bug.

## Shrinking and reporting

`shrink.rs` is a predicate-driven reducer (hierarchical schema reduction plus ddmin on the
token path). `minimize.rs` supplies the predicate for each finding kind by re-running the
oracle on replayed engines, then refreshes the evidence. Findings that minimize to the same
(engine, kind, schema, path, token) are one bug. `report.rs` renders a markdown issue draft per
bug and the engine x JSON Schema feature x tokenizer table (`features.rs` buckets schemas).

## XGrammar bridge

XGrammar and llama.cpp are Python, so `pybridge.rs` (one generic `PyEngine`) starts `bridge/xgrammar_bridge.py` or `bridge/llamacpp_bridge.py` and speaks one
JSON object per line over stdin/stdout (`init`, `compile`, `mask`, `feed`, `fork`, `drop`).
Masks travel as hex-encoded int32 words. If the process dies mid-call the engine reports a
crash finding and restarts the bridge on the next compile. torch and transformers are stubbed
inside the bridge, so only `xgrammar`, `numpy`, `pydantic` and `apache-tvm-ffi` are installed.

## Reproducibility

Every walk is seeded; a finding stores schema, token path and kind, and `sieve-df replay`
re-runs it. Engine versions are recorded in `stats.json` from the resolved `Cargo.lock`.
