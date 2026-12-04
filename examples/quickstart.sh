#!/usr/bin/env bash
# End-to-end demo on the bundled schemas with the built-in vocabulary (no downloads):
#   run -> shrink -> report, then replay one saved bug.
set -euo pipefail
cd "$(dirname "$0")/.."
out="${1:-out/quickstart}"
bin="cargo run -q --release -p maskfuzz --"

$bin run --engines llguidance,outlines-core --builtin --mutants 2 --walks 12 --out "$out/run"
$bin shrink "$out/run/findings.jsonl" --out "$out/shrunk"
$bin report --minimized "$out/shrunk/minimized.jsonl" --stats "$out/run/stats.json" --out "$out/report"

first="$(ls "$out"/report/issues/*.json | head -n1)"
echo "--- replaying $first"
$bin replay "$first"
echo "--- issue drafts: $out/report/issues/   results table: $out/report/results.md"
