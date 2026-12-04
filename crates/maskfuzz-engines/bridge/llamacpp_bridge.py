"""MaskFuzz <-> llama.cpp grammar sampler bridge (via llama-cpp-python): JSON lines over stdio.

Same protocol as the XGrammar bridge. `init` receives the path of a vocab-only GGUF written
by make_vocab_gguf.py. A session is a llama.cpp grammar sampler built from the GBNF that
llama.cpp's own JSON-schema converter produces; the mask is obtained by applying the
sampler to a candidate array holding every token and keeping the ones left finite.
"""
import ctypes
import json
import sys

import numpy as np
import llama_cpp
from llama_cpp.llama_grammar import json_schema_to_gbnf

state = {"vocab": None, "n": 0, "buf": None, "ptr": None, "sessions": {}, "next": 1, "allowed_cache": {}}


def op_init(req):
    params = llama_cpp.llama_model_default_params()
    params.vocab_only = True
    model = llama_cpp.llama_model_load_from_file(req["gguf"].encode(), params)
    if not model:
        raise RuntimeError("llama_model_load_from_file failed")
    state["model"] = model
    state["vocab"] = llama_cpp.llama_model_get_vocab(model)
    n = llama_cpp.llama_vocab_n_tokens(state["vocab"])
    state["n"] = n
    dt = np.dtype([("id", np.int32), ("logit", np.float32), ("p", np.float32)])
    buf = np.zeros(n, dtype=dt)
    buf["id"] = np.arange(n, dtype=np.int32)
    state["buf"] = buf
    state["ptr"] = buf.ctypes.data_as(ctypes.POINTER(llama_cpp.llama_token_data))
    return {"version": "llama-cpp-python " + getattr(llama_cpp, "__version__", "unknown"), "n_vocab": int(n)}


def new_session(smpl):
    sid = state["next"]
    state["next"] += 1
    state["sessions"][sid] = smpl
    return sid


def op_compile(req):
    schema = req["schema"]
    gbnf = json_schema_to_gbnf(schema)
    smpl = llama_cpp.llama_sampler_init_grammar(state["vocab"], gbnf.encode(), b"root")
    if not smpl:
        raise RuntimeError("llama_sampler_init_grammar failed (invalid or unsupported grammar)")
    return {"sid": new_session(smpl)}


def allowed_bits(sid):
    buf = state["buf"]
    buf["logit"] = 0.0
    cur = llama_cpp.llama_token_data_array(data=state["ptr"], size=state["n"], selected=-1, sorted=False)
    llama_cpp.llama_sampler_apply(state["sessions"][sid], ctypes.byref(cur))
    return np.isfinite(buf["logit"]) & (buf["logit"] > -1e30)


def op_mask(req):
    allowed = allowed_bits(req["sid"])
    state["allowed_cache"][req["sid"]] = allowed.copy()
    padded = np.zeros(((state["n"] + 31) // 32) * 32, dtype=bool)
    padded[: state["n"]] = allowed
    return {"mask_hex": np.packbits(padded, bitorder="little").tobytes().hex()}


def op_feed(req):
    sid, token = req["sid"], int(req["token"])
    allowed = state["allowed_cache"].get(sid)
    if allowed is None:
        allowed = allowed_bits(sid)
    # llama.cpp aborts the process when a grammar sampler is fed a token it cannot accept,
    # so refuse tokens its own mask excludes. Tokens the mask allows are fed for real: a
    # failure there is a genuine contradiction and surfaces as a crash.
    if token < 0 or token >= state["n"] or not allowed[token]:
        return {"ok": False, "error": "token not allowed by the llama.cpp grammar sampler"}
    llama_cpp.llama_sampler_accept(state["sessions"][sid], token)
    state["allowed_cache"].pop(sid, None)
    return {}


def op_fork(req):
    clone = llama_cpp.llama_sampler_clone(state["sessions"][req["sid"]])
    sid = new_session(clone)
    cached = state["allowed_cache"].get(req["sid"])
    if cached is not None:
        state["allowed_cache"][sid] = cached.copy()
    return {"sid": sid}


def op_drop(req):
    smpl = state["sessions"].pop(req["sid"], None)
    state["allowed_cache"].pop(req["sid"], None)
    if smpl is not None:
        llama_cpp.llama_sampler_free(smpl)
    return {}


def op_die(req):
    import os

    os._exit(139)


OPS = {"init": op_init, "compile": op_compile, "mask": op_mask, "feed": op_feed, "fork": op_fork, "drop": op_drop, "die": op_die}


def main():
    out = sys.stdout
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        req = json.loads(line)
        if req.get("op") == "quit":
            break
        try:
            reply = {"ok": True}
            reply.update(OPS[req["op"]](req))
        except Exception as e:  # noqa: BLE001
            reply = {"ok": False, "error": f"{type(e).__name__}: {e}"}
        out.write(json.dumps(reply) + "\n")
        out.flush()


if __name__ == "__main__":
    main()
