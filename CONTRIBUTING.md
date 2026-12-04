# Contributing to sieve-df

Thanks for helping. sieve-df is small on purpose: every piece is a plain Rust module with
tests, and everything it needs is free and open source.

## Setup

```bash
git clone https://github.com/Flotrpy/sieve-df && cd sieve-df
cargo build --workspace
cargo test --workspace
```

Optional extras (all free downloads):

| What | Command | Needed for |
|---|---|---|
| Qwen `tokenizer.json` | `scripts/fetch_tokenizer.sh` | runs with a real vocabulary |
| XGrammar bridge | `scripts/setup_xgrammar.sh` | the `xgrammar` engine and its tests |
| llama.cpp engine (optional) | `scripts/setup_llamacpp.sh` | the `llama.cpp` engine and its test (builds llama.cpp, a few minutes) |
| Schema corpora | `scripts/fetch_corpora.sh` | `--suite` / `--bench` runs |
| Nightly + cargo-fuzz | `rustup toolchain install nightly && cargo install cargo-fuzz` | `fuzz/` targets |

Tests that need an optional download skip themselves when it is missing, so a plain
`cargo test --workspace` always works.

## Before you open a pull request

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs the same commands, plus a short fuzz smoke test and the XGrammar bridge tests.

## Ground rules

- **One logical change per commit**, with a conventional message (`feat:`, `fix:`, `test:`,
  `refactor:`, `docs:`, `ci:`). Tests belong in the commit that adds the behaviour or in the
  next one.
- **No paid services.** No hosted LLMs, no API keys, nothing that needs a card. An optional
  local-model mutator may use Ollama but must stay off by default.
- **Oracles must be sound.** A finding is only worth reporting if the ground truth backs it:
  jsonschema-rs validation of a finished output, or a mask/feed contradiction. Anything
  heuristic (whitespace policy, unrepresentable floats) is filtered, not reported.
- **Panics in engines are findings, not crashes.** Wrap engines in `Guarded`; never let a
  third-party panic take the fuzzer down.
- **Known upstream bugs are pinned** in `crates/sieve-df-engines/tests/known_bugs.rs`. When a
  new engine release fixes one, the test fails: update or delete it in the same change that
  bumps the dependency.

## Adding an engine

1. Implement `sieve_df_core::Engine` and `Session` in `crates/sieve-df-engines/src/` (see
   `llguidance_engine.rs` for a linked crate and `xgrammar_engine.rs` for a subprocess).
   Convention: the EOS token is in the mask exactly when the output so far is complete.
2. Register it in `registry.rs` and add it to `ENGINE_NAMES`.
3. Add it to `tests/adapters.rs` (the generic "generates parseable JSON" check).

## Adding a mutation

Add a variant to `Op` in `crates/sieve-df-corpus/src/mutate.rs`, implement it in `apply`, and
list it in `ALL_OPS`. The `every_op_keeps_schemas_compilable` test checks that mutants still
compile with jsonschema-rs and that every op applies to at least one base schema.

## Reporting a bug found by sieve-df upstream

`sieve-df shrink` then `sieve-df report` writes one markdown draft per bug under
`out/report/issues/`, each with a minimal schema, token path and replay command. Read the
draft, try the replay, and trim anything that does not apply before filing.
