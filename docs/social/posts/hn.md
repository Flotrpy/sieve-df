Title:
Show HN: sieve-df, a fuzzer for LLM structured-output token masks

URL:
https://github.com/Flotrpy/sieve-df

First comment (post it right after submitting):
I wanted to test whether structured-output engines (llguidance, outlines-core, XGrammar, llama.cpp's grammar sampler) compute the right token mask for a JSON Schema, without needing a model. sieve-df loads only a tokenizer.json, does random token walks over each engine's mask, and uses jsonschema-rs to judge finished outputs. When engines disagree on a token it tries to finish the output and validates it to decide who is wrong, then shrinks each bug to a minimal schema plus token path and writes a markdown issue draft.

In one run, 1,612 raw findings collapsed into 79 distinct bugs. Five are pinned by tests in the repo (for example, outlines-core 0.2.14 doesn't escape quotes in property names).

Caveats: the walks use a small synthetic vocabulary, it was one run with no error bars, "too loose" verdicts rely on a random search, and I haven't reported anything upstream yet. Most of the work was making the fuzzer stop producing false findings; the write-up lists what fooled it. Feedback welcome, especially from the engine maintainers.
