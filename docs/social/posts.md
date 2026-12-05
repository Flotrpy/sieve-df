# Post copy

Every number comes from the run shown in `docs/images/` (84 schemas, 1,175 walks, 1,612 raw
findings, 79 minimized bugs; llguidance 1.9.1, outlines-core 0.2.14, XGrammar 0.2.9, built-in
synthetic vocabulary for the walks, Qwen2.5 tokenizer for the latency chart). "Raw findings"
include many duplicates of the same root cause, which is why the minimized count is lower.
Nothing here claims an upstream maintainer has confirmed a bug; check `docs/findings.md` for
the ones pinned by tests before quoting them.

## X / Twitter thread

**1/4** (image: `01-hero.png`)
Built sieve-df: a fuzzer for the token masks of LLM structured-output engines.
No model weights. Just a tokenizer.json, random token walks and jsonschema-rs as the judge.
llguidance, outlines-core, XGrammar, llama.cpp. Rust, MIT, free.

**2/4** (image: `07-pipeline.png`)
How it works: walk every engine along the same token path. Where their masks disagree, try to finish the output and validate it.
Valid finish exists -> the engine that blocked the token is too strict. None -> the one that allowed it is too loose.

**3/4** (image: `06-bug-card.png`)
Example it found and shrank automatically: outlines-core 0.2.14 doesn't escape quotes in property names, so its mask happily accepts `{"a"b": true}`, which isn't even valid JSON.
Every bug is cut down to a minimal schema + token path, with an issue draft ready to file.

**4/4** (image: `02-findings-by-verdict.png`)
84 schemas, 1,175 walks, 1,612 raw findings, 79 minimized bugs across three engines.
Repo + CLI: https://github.com/Flotrpy/sieve-df

## Dev post (dev.to / LinkedIn / Hacker News style)

**Title:** I fuzzed the token masks of four LLM structured-output engines without loading a model

Structured-output engines (llguidance, outlines-core, XGrammar, llama.cpp's grammar sampler)
turn a JSON Schema into a token mask applied at every decoding step. If the mask is wrong the
model either cannot produce a valid document, or produces an invalid one.

sieve-df needs no model weights: it loads a tokenizer.json and does random token walks over the
mask, weighted toward boundary tokens like `":`, `"},{"` and leading-space tokens. Oracles:

- contradiction: the mask allows a token the engine then rejects
- dead end: an allowed token leads to a state with no way out
- invalid output: EOS allowed for a document jsonschema-rs rejects
- disagreement: engines differ on one token, settled by finishing the output and validating it
- crashes and hangs

Findings are shrunk to a minimal schema plus token path (`04-shrinker.png`) and written as
markdown issue drafts, with an engine x JSON Schema feature table (`03-feature-heatmap.png`).

What it found so far (each pinned by a test in the repo): outlines-core does not escape quotes in
property names, ignores `minimum`, keeps `^`/`$` anchors in its regex and its compile does not
terminate on `{"type":"object"}`; llguidance blocks a raw DEL character inside strings.
More candidates (XGrammar `-0`, partial UTF-8) still need minimal reproductions.

Speed (`05-latency.png`): mask computation on the 151,665-token Qwen2.5 vocabulary, median
llguidance 5 us, outlines-core 0.4 us, XGrammar 207 us, llama.cpp 16.7 ms through a Python bridge.

Free and open source, no API keys. Rust workspace, cargo-fuzz targets, CI:
https://github.com/Flotrpy/sieve-df

## Image guide

| File | Size | Use |
|---|---|---|
| `01-hero.png` | 3200x1800 (16:9) | X header post, link preview |
| `square-hero.png` | 2160x2160 | Instagram, LinkedIn, Threads |
| `02-findings-by-verdict.png` | 16:9 | results by oracle verdict |
| `03-feature-heatmap.png` | 16:9 | where bugs hide |
| `04-shrinker.png` | 16:9 | shrinker |
| `05-latency.png` | 16:9 | benchmarks |
| `06-bug-card.png` | 16:9 | one concrete bug |
| `07-pipeline.png` | 16:9 | architecture |
| `08-terminal.png` | 16:9 | real CLI output |

Every image also exists in a dark variant under `docs/images/dark/`, as vector SVG/PDF under `docs/images/vector/`, and has ready-made alt text in `docs/images/ALT.md`. Design rationale and sources: `docs/social/DESIGN.md`.

Regenerate everything from fresh run output with `docs/social/make_images.py` (see its docstring).
