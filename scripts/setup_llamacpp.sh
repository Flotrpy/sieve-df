#!/usr/bin/env bash
# Optional: build llama-cpp-python (CPU only) into .venv for the llama.cpp grammar-sampler engine.
# Takes a few minutes: it compiles llama.cpp from the sdist. Needs cmake and a C++ compiler.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
[ -x "$root/.venv/bin/pip" ] || python3 -m venv "$root/.venv"
CMAKE_ARGS="-DGGML_NATIVE=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_SERVER=OFF -DLLAMA_CURL=OFF" \
  "$root/.venv/bin/pip" install --no-deps llama-cpp-python diskcache jinja2 markupsafe gguf numpy pyyaml tqdm
"$root/.venv/bin/python" -c "import llama_cpp; print('llama-cpp-python', llama_cpp.__version__)"
