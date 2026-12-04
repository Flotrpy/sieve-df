#!/usr/bin/env bash
# Download free public schema corpora into data/corpora/ (git-ignored):
#   1. JSON Schema Test Suite   (vendored inside the `jsonschema` sdist on PyPI)
#   2. JSONSchemaBench subsets  (Hugging Face dataset epfl-dlab/JSONSchemaBench, MIT)
# Needs python3; pyarrow is installed into a throw-away venv for the parquet conversion.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/data/corpora"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"

echo "== JSON Schema Test Suite"
python3 -m pip download jsonschema==4.23.0 --no-deps --no-binary :all: -d "$tmp" -q
tar xzf "$tmp"/jsonschema-4.23.0.tar.gz -C "$tmp"
rm -rf "$out/json-schema-test-suite"
mkdir -p "$out/json-schema-test-suite"
cp -r "$tmp"/jsonschema-4.23.0/json/tests "$out/json-schema-test-suite/tests"
echo "   $(find "$out/json-schema-test-suite" -name '*.json' | wc -l) files"

echo "== JSONSchemaBench"
python3 -m venv "$tmp/venv"
"$tmp/venv/bin/pip" install -q pyarrow
mkdir -p "$out/jsonschemabench"
subsets="${SUBSETS:-Handwritten Github_easy Github_medium Kubernetes Snowplow JsonSchemaStore Glaiveai2K WashingtonPost Synthesized}"
for s in $subsets; do
  curl -fsSL "https://huggingface.co/datasets/epfl-dlab/JSONSchemaBench/resolve/main/data/${s}-00000-of-00001.parquet" -o "$tmp/$s.parquet"
  "$tmp/venv/bin/python" - "$tmp/$s.parquet" "$out/jsonschemabench/$s.jsonl" <<'PY'
import json, sys
import pyarrow.parquet as pq
rows = pq.read_table(sys.argv[1]).to_pylist()
with open(sys.argv[2], "w") as f:
    for r in rows:
        try:
            schema = json.loads(r["json_schema"])
        except Exception:
            continue
        f.write(json.dumps({"id": r["unique_id"], "schema": schema}) + "\n")
print(f"   {sys.argv[2].rsplit('/', 1)[-1]}: {len(rows)} schemas")
PY
done
