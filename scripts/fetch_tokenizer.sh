#!/usr/bin/env bash
# Download an ungated tokenizer.json from Hugging Face (free, no token needed).
# Usage: scripts/fetch_tokenizer.sh [repo] [out-name]
set -euo pipefail
repo="${1:-Qwen/Qwen2.5-0.5B-Instruct}"
name="${2:-qwen2.5}"
dir="$(cd "$(dirname "$0")/.." && pwd)/data/tokenizers"
mkdir -p "$dir"
curl -fsSL "https://huggingface.co/${repo}/resolve/main/tokenizer.json" -o "${dir}/${name}.json"
echo "saved ${dir}/${name}.json"
