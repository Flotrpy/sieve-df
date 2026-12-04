# Bugs found so far

Every item below is pinned by a test in
[`crates/sieve-df-engines/tests/known_bugs.rs`](../crates/sieve-df-engines/tests/known_bugs.rs),
so it stays honest: when an upstream release fixes it, the test fails and this file should be
updated. Versions tested: llguidance 1.9.1, outlines-core 0.2.14 (built-in synthetic vocabulary).

| Engine | Finding | Minimal reproduction |
|---|---|---|
| outlines-core | Quotes in property names are not escaped, so the mask accepts `{"a"b":true}` (invalid JSON) and rejects the correct `{"a\"b":true}` | `{"type":"object","properties":{"a\"b":{"type":"boolean"}},"required":["a\"b"]}` |
| outlines-core | `minimum` is ignored: `-5` is accepted | `{"type":"integer","minimum":0}` |
| outlines-core | Compilation does not terminate in reasonable time (regex DFA state explosion) | `{"type":"object"}` or `{"type":"array"}` |
| outlines-core | `pattern` anchors stay in the generated regex, so the schema is rejected as "incompatible vocabulary" | `{"type":"string","pattern":"^https?://"}` |
| llguidance | A raw U+007F (DEL) inside a string is blocked although it is legal JSON | `{"type":"string"}`, document `"a\u007fb"` |

## Seen in runs, not yet pinned

Findings from fuzzing runs that still need a minimal, test-backed reproduction before filing:

- xgrammar blocks `0` right after `-` in an integer (`-0` is valid JSON).
- xgrammar allows invalid partial UTF-8 bytes inside strings.
- llguidance blocks some hex digits after `\u` in strings.

Reproduce a candidate with `sieve-df run`, then `sieve-df shrink` and `sieve-df report`; each bug
gets a markdown issue draft ready to file upstream.
