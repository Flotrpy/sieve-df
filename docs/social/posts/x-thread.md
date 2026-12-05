1/5 (image: 01-hero.png)
I built sieve-df: a fuzzer for the token masks of LLM structured-output engines. No model weights, just a tokenizer.json, random token walks and jsonschema-rs as the judge. Rust, MIT, free. llguidance, outlines-core, XGrammar, llama.cpp.

2/5 (image: 07-pipeline.png)
How it works: walk every engine along the same token path. Where masks disagree, try to finish the output and validate it. A valid finish exists: the engine that blocked the token is too strict. None: the one that allowed it is too loose.

3/5 (image: 06-bug-card.png)
One it found and shrank by itself: outlines-core 0.2.14 doesn't escape quotes in property names, so the mask accepts {"a"b": true}, which isn't valid JSON. Every bug gets a minimal schema, a token path and a markdown issue draft.

4/5 (image: 02-findings-by-verdict.png)
One run: 84 schemas, 1,175 walks, 1,612 raw findings. After shrinking and de-duplication that is 79 distinct bugs. Raw counts repeat the same cause, so don't read them as bug counts.

5/5
Most of the work was making the fuzzer stop lying: floats the parser can't hold, XGrammar's strict_mode default, whitespace policy, a completion search that gave up too early. Write-up and code: github.com/Flotrpy/sieve-df
