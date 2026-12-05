Subreddit: r/rust (check the sub's self-promotion rules first)

Title:
sieve-df: a Rust fuzzer for LLM structured-output engines (llguidance, outlines-core as linked crates)

Body:
I wrote a differential fuzzer for the token masks that structured-output engines compute from a JSON Schema. It links llguidance and outlines-core directly as crates, drives XGrammar and llama.cpp through a small Python subprocess that speaks JSON lines, and uses jsonschema-rs as the oracle for finished outputs. No model weights are needed, only a tokenizer.json.

Rust-specific bits that might interest people: engine panics are isolated with catch_unwind behind a Guarded wrapper and reported as findings, the cargo-fuzz targets get coverage feedback from the engines (and jsonschema), and a thread-with-timeout approach to an engine whose compile step can blow up taught me that abandoned threads keep burning CPU, so I now check the regex DFA size against a budget before compiling.

One run: 84 schemas, 1,175 walks, 1,612 raw findings, 79 distinct minimized bugs. The limits are in the README (small synthetic vocabulary, single run, nothing reported upstream yet).

https://github.com/Flotrpy/sieve-df
