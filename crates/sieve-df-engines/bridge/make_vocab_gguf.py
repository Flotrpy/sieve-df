"""Convert a Hugging Face byte-level `tokenizer.json` into a vocab-only GGUF file.

llama.cpp builds its grammar sampler from a model vocabulary; sieve-df has no model
weights, so we write a GGUF that carries only the tokenizer (plus the handful of
hyper-parameters llama.cpp insists on) and load it with `vocab_only=True`.
"""
import json
import sys

import gguf


def convert(tokenizer_json: str, out_path: str, eos_id: int) -> None:
    with open(tokenizer_json, encoding="utf-8") as f:
        tj = json.load(f)
    vocab = tj["model"]["vocab"]
    size = max(vocab.values()) + 1
    tokens = [f"[PAD{i}]" for i in range(size)]
    types = [gguf.TokenType.UNUSED] * size
    for tok, i in vocab.items():
        tokens[i] = tok
        types[i] = gguf.TokenType.NORMAL
    for a in tj.get("added_tokens", []):
        i = a["id"]
        if i >= size:
            tokens.extend(f"[PAD{j}]" for j in range(size, i + 1))
            types.extend([gguf.TokenType.UNUSED] * (i + 1 - size))
            size = i + 1
        tokens[i] = a["content"]
        types[i] = gguf.TokenType.CONTROL if a.get("special") else gguf.TokenType.USER_DEFINED
    merges = [m if isinstance(m, str) else " ".join(m) for m in tj["model"].get("merges", [])]

    w = gguf.GGUFWriter(out_path, "llama")
    w.add_name("sieve-df-vocab")
    for key, val in (
        ("context_length", 2048), ("embedding_length", 64), ("block_count", 1),
        ("feed_forward_length", 64), ("attention.head_count", 1), ("attention.head_count_kv", 1),
    ):
        w.add_uint32(f"llama.{key}", val)
    w.add_float32("llama.attention.layer_norm_rms_epsilon", 1e-5)
    w.add_tokenizer_model("gpt2")
    w.add_tokenizer_pre("qwen2")
    w.add_token_list(tokens)
    w.add_token_types(types)
    w.add_token_merges(merges)
    w.add_eos_token_id(eos_id)
    w.add_bos_token_id(eos_id)
    w.write_header_to_file()
    w.write_kv_data_to_file()
    w.write_tensors_to_file()
    w.close()


if __name__ == "__main__":
    convert(sys.argv[1], sys.argv[2], int(sys.argv[3]))
