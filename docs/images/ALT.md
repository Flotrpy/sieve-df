# Alt text

Plain-language descriptions for screen readers and for post alt-text fields.

- `01-hero.png`: Title card for sieve-df, a fuzzer for LLM structured-output engines, with a table of 84 schemas, 1,175 walks, 1,612 raw findings and 79 minimized bugs split by engine (llguidance, outlines-core, xgrammar).
- `02-findings-by-verdict.png`: Three bar panels, one per engine, counting findings by verdict. Invalid outputs: llguidance 0, outlines-core 154, xgrammar 40.
- `03-feature-heatmap.png`: Heatmap of findings per schema for nine JSON Schema features across the engines; darker blue means more findings.
- `04-shrinker.png`: Dot plot of schema size before and after minimization for the 14 bugs that shrank most; 79 bugs were minimized in total.
- `05-latency.png`: Dot plot of median and 95th-percentile mask computation time per engine on a log scale. Medians: llguidance 5.2 µs, outlines-core 0.4 µs, xgrammar 207 µs, llama.cpp 16.7 ms.
- `06-bug-card.png`: A minimal JSON Schema next to the output an engine's mask accepted, with the character the reference validator rejects underlined.
- `07-pipeline.png`: Six numbered steps: schemas, walks, oracles, arbitration, shrinker, report.
- `08-terminal.png`: Terminal output of a sieve-df run and shrink command with the per-engine result table.
- `square-hero.png`: Square version of the title card with the headline counts.
