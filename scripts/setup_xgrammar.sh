#!/usr/bin/env bash
# Create .venv with XGrammar. torch and transformers are NOT installed: the bridge
# stubs them (XGrammar only needs them for GPU kernels and type annotations),
# which keeps the download small and free of GPU stacks.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
python3 -m venv "$root/.venv"
"$root/.venv/bin/pip" install -q --no-deps xgrammar apache-tvm-ffi pydantic pydantic-core \
  annotated-types typing-inspection typing-extensions numpy
"$root/.venv/bin/python" - <<'PY'
from importlib.metadata import version
print("xgrammar", version("xgrammar"))
PY
