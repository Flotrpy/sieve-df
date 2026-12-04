"""sieve-df <-> XGrammar bridge: JSON lines over stdin/stdout.

Requests are single-line JSON objects with an "op" field; every request gets
exactly one single-line JSON reply. stdout carries only protocol traffic.
"""
import json
import sys
import types


class _Stub(types.ModuleType):
    """Stand-in for heavy optional dependencies that XGrammar only touches in annotations."""

    __version__ = "0.0.0"
    __path__ = []

    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        if name == "cuda":
            return types.SimpleNamespace(is_available=lambda: False)
        return type(name, (), {"__init__": lambda self, *a, **k: None})


for _name in ("torch", "transformers"):
    try:
        __import__(_name)
    except Exception:
        sys.modules[_name] = _Stub(_name)

import numpy as np
import xgrammar as xgr

state = {"compiler": None, "words": 0, "eos": 0, "cache": {}, "sessions": {}, "next": 1}


def op_init(req):
    tokens = [bytes.fromhex(h) for h in req["tokens_hex"]]
    eos = int(req["eos"])
    info = xgr.TokenizerInfo(
        tokens, vocab_type=xgr.VocabType.RAW, vocab_size=len(tokens), stop_token_ids=[eos]
    )
    state["compiler"] = xgr.GrammarCompiler(info, cache_enabled=False)
    state["words"] = (len(tokens) + 31) // 32
    state["eos"] = eos
    try:
        from importlib.metadata import version

        ver = version("xgrammar")
    except Exception:  # noqa: BLE001
        ver = "unknown"
    return {"version": ver}


def new_session(matcher):
    sid = state["next"]
    state["next"] += 1
    state["sessions"][sid] = matcher
    return sid


def op_compile(req):
    # strict_mode=False follows the JSON Schema spec (additional properties allowed by default).
    compiled = state["compiler"].compile_json_schema(req["schema"], strict_mode=False)
    return {"sid": new_session(xgr.GrammarMatcher(compiled))}


def op_mask(req):
    bm = np.full((1, state["words"]), -1, dtype=np.int32)
    state["sessions"][req["sid"]].fill_next_token_bitmask(bm, 0)
    return {"mask_hex": bm.astype("<i4").tobytes().hex()}


def op_feed(req):
    if not state["sessions"][req["sid"]].accept_token(int(req["token"])):
        return {"ok": False, "error": "accept_token returned false"}
    return {}


def op_fork(req):
    return {"sid": new_session(state["sessions"][req["sid"]].fork())}


def op_drop(req):
    state["sessions"].pop(req["sid"], None)
    return {}


def op_die(req):
    # Test hook: simulate a native crash of the XGrammar process.
    import os

    os._exit(139)


OPS = {"die": op_die, "init": op_init, "compile": op_compile, "mask": op_mask, "feed": op_feed, "fork": op_fork, "drop": op_drop}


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
        except Exception as e:  # noqa: BLE001 - report every failure to the fuzzer
            reply = {"ok": False, "error": f"{type(e).__name__}: {e}"}
        out.write(json.dumps(reply) + "\n")
        out.flush()


if __name__ == "__main__":
    main()
