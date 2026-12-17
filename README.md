<div align="center">

# sieve-df

[![Spark](https://spark.entire.vc/badges/flotrpy-sieve-df/spark.svg?style=flat&theme=orange&metric=none)](https://spark.entire.vc/tools/flotrpy-sieve-df?utm_source=github&utm_medium=readme&utm_campaign=badge&utm_content=flat-orange-none)

**Coverage-guided differential fuzzer for LLM structured-output engines**

[![CI](https://github.com/Flotrpy/sieve-df/actions/workflows/ci.yml/badge.svg)](https://github.com/Flotrpy/sieve-df/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.87%2B-orange.svg?logo=rust)](https://www.rust-lang.org)
[![Engines](https://img.shields.io/badge/engines-llguidance%20%C2%B7%20outlines--core%20%C2%B7%20XGrammar%20%C2%B7%20llama.cpp-8A2BE2.svg)](#what-it-finds)
[![No model weights](https://img.shields.io/badge/model%20weights-none%20needed-brightgreen.svg)](#sieve-df)
[![Free & open source](https://img.shields.io/badge/cost-%240%20%C2%B7%20no%20API%20keys-success.svg)](#sieve-df)
[![PRs welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)](CONTRIBUTING.md)

</div>

---

## sieve-df

At every decoding step sieve-df checks whether an engine's token mask allows exactly the
right tokens for a JSON Schema. It needs **no model weights**: it loads an ungated
`tokenizer.json` (for example a Qwen tokenizer from Hugging Face) and does random token walks
over the mask, weighted toward boundary tokens such as `":`, `"},{"` and leading-space tokens.

| Engine | How it is driven |
|---|---|
| [llguidance](https://github.com/guidance-ai/llguidance) | Rust crate, linked directly |
| [outlines-core](https://github.com/dottxt-ai/outlines-core) | Rust crate, linked directly |
| [XGrammar](https://github.com/mlc-ai/xgrammar) | Python, through a JSON-lines subprocess bridge |
| [llama.cpp](https://github.com/ggml-org/llama.cpp) grammar sampler (optional) | via llama-cpp-python and a vocab-only GGUF generated from `tokenizer.json`; `scripts/setup_llamacpp.sh`; needs a real tokenizer |

Everything is free and open source; nothing needs an account, API key or card.

## What it finds

1. **Contradictions** – the mask allows a token, but the engine rejects it when it is fed.
2. **Dead ends** – an allowed token leads to a state with an empty mask that cannot finish.
3. **Disagreements** – two engines differ on one token. To decide who is right sieve-df tries to
   finish the output and validates it with [jsonschema-rs](https://github.com/Stranger6667/jsonschema):
   a valid finish means the *blocking* engine is too strict; if none can be produced, the
   *allowing* engine is too loose.
4. **Invalid outputs** (EOS allowed for a document that violates the schema), **crashes** (engine
   panics, isolated) and **hangs** (compile blow-ups).

Each bug is shrunk to a minimal schema plus token path, written as a markdown issue draft, and
counted in an engine x JSON Schema feature x tokenizer table.

## Quick start

```bash
cargo build --release
examples/quickstart.sh            # built-in vocabulary, bundled schemas, no downloads
```

With a real tokenizer and the other engines:

```bash
scripts/fetch_tokenizer.sh        # Qwen2.5 tokenizer.json -> data/tokenizers/qwen2.5.json
scripts/setup_xgrammar.sh         # optional: .venv with XGrammar (no torch needed)
scripts/fetch_corpora.sh          # optional: JSON Schema Test Suite + JSONSchemaBench

target/release/sieve-df run \
  --tokenizer data/tokenizers/qwen2.5.json \
  --engines llguidance,outlines-core,xgrammar \
  --builtin --mcp examples/mcp \
  --suite data/corpora/json-schema-test-suite \
  --bench data/corpora/jsonschemabench --bench-subsets Handwritten,Kubernetes \
  --mutants 3 --walks 20 --out out/run
```

## Commands

| Command | Purpose |
|---|---|
| `sieve-df run` | fuzz: random walks (`--mode single\|differential\|both`) over the selected schemas; writes `findings.jsonl`, `findings/*.json`, `stats.json`. `--fail-on-findings` exits 1 if anything was found |
| `sieve-df replay <findings>` | re-run saved findings and report whether they still reproduce. `--expect fixed` exits 1 if any still does (regression gate after an engine upgrade); `--expect reproduced` exits 1 if any is gone |
| `sieve-df shrink <findings>` | reduce findings to a minimal schema + token path, deduplicated into unique bugs (`minimized.jsonl`) |
| `sieve-df report --minimized …` | write one markdown issue draft per bug, `results.md/csv` and `index.md` |
| `sieve-df bench` | compile and mask-computation latency per engine |

Schema sources for `run` and `bench`: `--schemas` (files/dirs), `--mcp` (MCP tool definitions),
`--suite` (JSON Schema Test Suite), `--bench` (JSONSchemaBench), `--builtin`, plus `--mutants N`
to add mutated variants (nested `anyOf`, `$ref` recursion, `pattern`, unicode enums, escaped
keys, bounds), `--filter`, `--limit`, `--shuffle`.

## Coverage-guided fuzzing

`fuzz/` holds cargo-fuzz targets that feed mutated schemas and walks to the linked engines
with libFuzzer's coverage feedback; see [fuzz/README.md](fuzz/README.md).

## Using it in CI

```bash
# Fail the job when a fuzz run finds anything new
sieve-df run --builtin --walks 20 --fail-on-findings --out out/run

# After bumping an engine, check that the bugs in docs/findings.md stayed fixed
sieve-df replay out/minimized.jsonl --expect fixed
```

Tagged releases attach prebuilt binaries for Linux, macOS and Windows (see the
[releases page](https://github.com/Flotrpy/sieve-df/releases)).

## Documentation

- [docs/findings.md](docs/findings.md) – bugs found so far, each pinned by a test
- [docs/architecture.md](docs/architecture.md) – design, oracles, bridge protocol
- [CONTRIBUTING.md](CONTRIBUTING.md) – setup, rules, adding engines and mutations

## License

MIT
