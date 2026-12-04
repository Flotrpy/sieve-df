# cargo-fuzz targets

Coverage-guided fuzzing of the linked engines (llguidance, outlines-core). libFuzzer
keeps inputs that reach new engine code; each input drives schema generation and
random walks on the built-in synthetic vocabulary, so no downloads are needed.

```bash
cargo install cargo-fuzz            # once; needs a nightly toolchain
cd fuzz
cargo +nightly fuzz run walk_diff   # structure-aware: mutate a bundled schema, then walk
cargo +nightly fuzz run schema_json # raw bytes as a JSON schema
```

A run fails (and libFuzzer stores the input in `fuzz/artifacts/`) on an engine panic or on
a finding of a kind listed in `MASKFUZZ_FUZZ_FAIL_ON` (default `contradiction,dead_end,crash`;
`all` also fails on disagreements and invalid outputs, which currently include known
upstream bugs). The panic message holds the finding as JSON, ready for `maskfuzz replay`.

Reproduce a stored crash: `cargo +nightly fuzz run walk_diff fuzz/artifacts/walk_diff/<file>`.
