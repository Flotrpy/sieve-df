I built a fuzzer for the part of LLM tooling that decides whether JSON output is valid: the token mask.

Structured-output engines such as llguidance, outlines-core, XGrammar and llama.cpp's grammar sampler turn a JSON Schema into a mask applied at every decoding step. If the mask is wrong, the model either can't produce a valid document or produces an invalid one.

sieve-df tests that without loading any model. It needs only a tokenizer.json, does random token walks over each engine's mask, and uses jsonschema-rs to judge finished outputs. When two engines disagree on a token, it tries to finish the output and validates it to decide which one is wrong. Each bug is shrunk to a minimal schema and token path and written up as a markdown issue draft.

One run produced 1,612 raw findings, which collapsed into 79 distinct minimized bugs. For example, outlines-core 0.2.14 does not escape quotes in property names, so its mask accepts output that isn't valid JSON.

The part I'd stress: most of the effort went into making the fuzzer honest. Floats the parser can't hold, a default in XGrammar that forbids additional properties, whitespace policy, and a search that gave up too early all produced confident false findings until I fixed them.

Limits: the walks use a small synthetic vocabulary, it was a single run with no error bars, and nothing has been reported to the maintainers yet.

Rust, MIT licensed, free to run: https://github.com/Flotrpy/sieve-df

#opensource #rust #llm #testing
