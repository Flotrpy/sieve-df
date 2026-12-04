#!/usr/bin/env python3
"""Render the social/dev-post images for sieve-df from real run output.

    sieve-df run    ... --out RUN        (writes RUN/stats.json, RUN/findings.jsonl)
    sieve-df shrink RUN/findings.jsonl --out SHRUNK
    sieve-df bench  ... --json BENCH.json
    python3 docs/social/make_images.py RUN SHRUNK BENCH.json docs/images

Every number on every image is read from those files; nothing is typed in by hand.
Needs only matplotlib. Dark surface and series colours come from a palette validated
for colour-vision deficiency (blue, orange, aqua, yellow; one fixed colour per engine).
"""
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from matplotlib import font_manager
from matplotlib.colors import LinearSegmentedColormap
from matplotlib.patches import FancyBboxPatch

for f in list(Path("/usr/share/fonts/opentype/inter").glob("Inter-*.otf")):
    font_manager.fontManager.addfont(str(f))
plt.rcParams["font.family"] = ["Inter", "DejaVu Sans"]

SURFACE, SURFACE2 = "#191919", "#222222"
TEXT, TEXT2, GRID = "#efefef", "#9c9c9c", "#2e2e2e"
ENGINES = ["llguidance", "outlines-core", "xgrammar", "llama.cpp"]
COLOR = {"llguidance": "#338ced", "outlines-core": "#e76624", "xgrammar": "#00a888", "llama.cpp": "#d28e05"}
W, H, DPI = 16, 9, 200
MONO = "DejaVu Sans Mono"


def canvas(w=W, h=H):
    fig = plt.figure(figsize=(w, h), dpi=DPI, facecolor=SURFACE)
    return fig


def header(fig, title, sub, y=0.93):
    fig.text(0.05, y, title, color=TEXT, fontsize=30, fontweight="bold", va="top")
    fig.text(0.05, y - 0.075, sub, color=TEXT2, fontsize=14, va="top")


def footer(fig, extra=""):
    fig.text(0.05, 0.035, "sieve-df  ·  github.com/Flotrpy/sieve-df" + extra, color=TEXT2, fontsize=10.5, va="bottom")


def style_axes(ax):
    ax.set_facecolor(SURFACE)
    for s in ax.spines.values():
        s.set_visible(False)
    ax.tick_params(colors=TEXT2, length=0, labelsize=11)
    ax.grid(axis="x", color=GRID, linewidth=1)
    ax.set_axisbelow(True)


def legend_row(fig, engines, x=0.05, y=0.79):
    for e in engines:
        fig.text(x, y, "\u25cf", color=COLOR[e], fontsize=15, va="center")
        fig.text(x + 0.016, y, e, color=TEXT, fontsize=12.5, va="center")
        x += 0.016 + 0.0085 * len(e) + 0.035


def save(fig, out, name):
    p = Path(out) / name
    fig.savefig(p, facecolor=SURFACE, dpi=DPI)
    plt.close(fig)
    print("wrote", p)


def load(run, shrunk, bench):
    stats = json.load(open(Path(run) / "stats.json"))
    mins = [json.loads(l) for l in open(Path(shrunk) / "minimized.jsonl") if l.strip()]
    b = json.load(open(bench))
    return stats, mins, b


def pretty_kind(k):
    return k.replace("_", " ")


# ---------------------------------------------------------------- 1. hero
def hero(stats, mins, out):
    fig = canvas()
    fig.text(0.05, 0.90, "sieve-df", color=TEXT, fontsize=64, fontweight="bold", va="top")
    fig.text(0.05, 0.745, "Fuzzing the token masks of LLM structured-output engines.", color=TEXT, fontsize=22, va="top")
    fig.text(0.05, 0.69, "No model weights. One tokenizer.json, random walks, and jsonschema-rs as the judge.", color=TEXT2, fontsize=15, va="top")
    engines = [e for e in ENGINES if e in stats["engines"]]
    schemas = max(s["schemas_tested"] for s in stats["engines"].values())
    walks = sum(s["walks"] for s in stats["engines"].values())
    raw = sum(sum(s["by_kind"].values()) for s in stats["engines"].values())
    tiles = [(f"{schemas}", "schemas fuzzed"), (f"{walks:,}", "random token walks"), (f"{raw:,}", "raw findings"), (f"{len(mins)}", "minimized bugs")]
    x0, tw, gap = 0.05, 0.215, 0.018
    for i, (num, label) in enumerate(tiles):
        x = x0 + i * (tw + gap)
        fig.patches.append(FancyBboxPatch((x, 0.30), tw, 0.25, boxstyle="round,pad=0,rounding_size=0.012", transform=fig.transFigure, facecolor=SURFACE2, edgecolor="none", figure=fig))
        fig.text(x + 0.02, 0.485, num, color=TEXT, fontsize=44, fontweight="bold", va="top")
        fig.text(x + 0.02, 0.345, label, color=TEXT2, fontsize=14, va="center")
    legend_row(fig, engines, y=0.205)
    fig.text(0.05, 0.135, "contradictions  ·  dead ends  ·  disagreements  ·  invalid outputs  ·  crashes  ·  hangs", color=TEXT2, fontsize=13, va="center")
    footer(fig)
    save(fig, out, "01-hero.png")


# ---------------------------------------------------------------- 2. findings by kind
def by_kind(stats, out):
    kinds = ["too_strict", "too_loose", "invalid_output", "hang", "contradiction", "dead_end", "crash"]
    engines = [e for e in ENGINES if e in stats["engines"]]
    present = [k for k in kinds if any(stats["engines"][e]["by_kind"].get(k, 0) for e in engines)]
    fig = canvas()
    header(fig, "What each engine gets wrong", "Distinct findings per oracle verdict, same schemas and walks for every engine.")
    legend_row(fig, engines)
    ax = fig.add_axes([0.2, 0.12, 0.74, 0.58])
    style_axes(ax)
    n = len(engines)
    bar_h = 0.8 / n
    for j, e in enumerate(engines):
        vals = [stats["engines"][e]["by_kind"].get(k, 0) for k in present]
        ys = np.arange(len(present)) + (j - (n - 1) / 2) * bar_h
        ax.barh(ys, vals, height=bar_h - 0.04, color=COLOR[e], zorder=3)
        for y, v in zip(ys, vals):
            if v:
                ax.text(v + max(1, 0.01 * ax.get_xlim()[1]), y, f"{v}", color=TEXT, va="center", fontsize=10.5)
    ax.set_yticks(range(len(present)))
    ax.set_yticklabels([pretty_kind(k) for k in present], color=TEXT, fontsize=13)
    ax.invert_yaxis()
    xmax = max(stats["engines"][e]["by_kind"].get(k, 0) for e in engines for k in present)
    ax.set_xlim(0, xmax * 1.12)
    footer(fig)
    save(fig, out, "02-findings-by-kind.png")


# ---------------------------------------------------------------- 3. heatmap
def heatmap(stats, out):
    engines = [e for e in ENGINES if e in stats["engines"]]
    schemas = max(s["schemas_tested"] for s in stats["engines"].values())
    tested_any = Counter()
    for e in engines:
        for f, c in stats["engines"][e]["by_feature"].items():
            tested_any[f] = max(tested_any[f], c["tested"])
    # Skip features nearly every schema has (they say nothing) and ones with too few schemas.
    feats = [f for f, n in tested_any.items() if 10 <= n <= 0.75 * schemas and f != "type_other"]

    def rate(e, f):
        c = stats["engines"][e]["by_feature"].get(f, {"tested": 0, "findings": 0})
        return c["findings"] / c["tested"] if c["tested"] else 0.0

    feats = sorted(feats, key=lambda f: -max(rate(e, f) for e in engines))[:13]
    mat = np.array([[rate(e, f) for e in engines] for f in feats])
    tested = np.array([[stats["engines"][e]["by_feature"].get(f, {}).get("tested", 0) for e in engines] for f in feats])
    fig = canvas()
    header(fig, "Where the bugs hide", "Raw findings per schema, by JSON Schema feature (brighter = more). Small grey number: schemas tested.")
    ax = fig.add_axes([0.2, 0.1, 0.74, 0.64])
    ax.set_facecolor(SURFACE)
    cmap = LinearSegmentedColormap.from_list("seq", ["#222222", "#1d4f8f", "#338ced", "#a9d2f8"])
    ax.imshow(mat, cmap=cmap, aspect="auto", vmin=0, vmax=max(mat.max(), 1))
    for i in range(mat.shape[0]):
        for j in range(mat.shape[1]):
            bright = mat[i, j] > mat.max() * 0.55
            ax.text(j, i - 0.08, f"{mat[i, j]:.1f}", ha="center", va="center", fontsize=15, fontweight="bold", color="#101010" if bright else TEXT)
            ax.text(j, i + 0.27, f"n={tested[i, j]}", ha="center", va="center", fontsize=9, color="#3a3a3a" if bright else TEXT2)
    ax.set_xticks(range(len(engines)))
    ax.set_xticklabels(engines, color=TEXT, fontsize=13)
    ax.xaxis.tick_top()
    ax.set_yticks(range(len(feats)))
    ax.set_yticklabels(feats, color=TEXT, fontsize=12)
    ax.tick_params(length=0)
    for sp in ax.spines.values():
        sp.set_visible(False)
    for k in np.arange(-0.5, mat.shape[1], 1):
        ax.axvline(k, color=SURFACE, lw=3)
    for k in np.arange(-0.5, mat.shape[0], 1):
        ax.axhline(k, color=SURFACE, lw=3)
    footer(fig, "   ·   features present in over 75% of schemas are omitted")
    save(fig, out, "03-feature-heatmap.png")


# ---------------------------------------------------------------- 4. shrinker
def shrinker(mins, out):
    rows = sorted(mins, key=lambda m: -m["original_schema_bytes"])[:16]
    fig = canvas()
    ratios = [m["original_schema_bytes"] / max(1, len(json.dumps(m["finding"]["schema"], separators=(",", ":")))) for m in mins]
    med = float(np.median(ratios))
    header(fig, "Every bug is cut down to a minimal case", f"Schema size before and after minimization. Median reduction across {len(mins)} bugs: {med:.0f}x.")
    ax = fig.add_axes([0.23, 0.12, 0.72, 0.62])
    style_axes(ax)
    ax.set_xscale("log")
    ax.xaxis.set_major_locator(matplotlib.ticker.FixedLocator([40, 60, 100, 200, 400, 800]))
    ax.xaxis.set_minor_locator(matplotlib.ticker.NullLocator())
    for i, m in enumerate(rows):
        a = m["original_schema_bytes"]
        b = max(1, len(json.dumps(m["finding"]["schema"], separators=(",", ":"))))
        c = COLOR.get(m["finding"]["engine"], TEXT2)
        ax.plot([b, a], [i, i], color=c, lw=2.5, alpha=0.55, zorder=2, solid_capstyle="round")
        ax.scatter([a], [i], s=70, color=SURFACE, edgecolor=c, linewidth=2, zorder=3)
        ax.scatter([b], [i], s=70, color=c, zorder=4)
    ax.set_yticks(range(len(rows)))
    ax.set_yticklabels([f"{m['finding']['engine']}  {pretty_kind(m['finding']['kind']['kind']) if m['finding']['kind']['kind'] != 'disagreement' else m['finding']['kind']['verdict'].replace('_', ' ')}" for m in rows], color=TEXT, fontsize=10.5)
    ax.invert_yaxis()
    ax.set_xlabel("schema bytes (log scale)   hollow = original   solid = minimized", color=TEXT2, fontsize=11)
    ax.xaxis.set_major_formatter(matplotlib.ticker.FuncFormatter(lambda v, _: f"{int(v)}"))
    footer(fig)
    save(fig, out, "04-shrinker.png")


# ---------------------------------------------------------------- 5. latency
def fmt_us(v):
    return f"{v:,.1f} \u00b5s" if v < 10 else f"{v:,.0f} \u00b5s"


def latency(bench, out, vocab_note):
    engines = [e for e in ENGINES if e in bench]
    fig = canvas()
    header(fig, "Mask latency", f"Time to compute one token mask, {vocab_note}. Dot = median, bar to p95.")
    legend_row(fig, engines)
    ax = fig.add_axes([0.2, 0.12, 0.74, 0.58])
    style_axes(ax)
    ax.set_xscale("log")
    for i, e in enumerate(engines):
        p50, p95 = bench[e]["mask_us_p50"], bench[e]["mask_us_p95"]
        ax.plot([p50, p95], [i, i], color=COLOR[e], lw=5, alpha=0.45, solid_capstyle="round", zorder=2)
        ax.scatter([p95], [i], s=110, color=SURFACE, edgecolor=COLOR[e], linewidth=2.5, zorder=3)
        ax.scatter([p50], [i], s=170, color=COLOR[e], zorder=4)
        ax.text(p95 * 1.35, i, f"median {fmt_us(p50)}   p95 {fmt_us(p95)}", color=TEXT, va="center", fontsize=12.5)
    ax.set_yticks(range(len(engines)))
    ax.set_yticklabels(engines, color=TEXT, fontsize=13)
    ax.invert_yaxis()
    lo = min(bench[e]["mask_us_p50"] for e in engines) / 3
    hi = max(bench[e]["mask_us_p95"] for e in engines) * 25
    ax.set_xlim(lo, hi)
    ax.set_ylim(len(engines) - 0.5, -0.5)
    ax.xaxis.set_major_locator(matplotlib.ticker.FixedLocator([1, 10, 100, 1e3, 1e4, 1e5]))
    ax.xaxis.set_major_formatter(matplotlib.ticker.FuncFormatter(lambda v, _: f"{v:g} \u00b5s" if v < 1e3 else f"{v / 1e3:g} ms"))
    ax.xaxis.set_minor_locator(matplotlib.ticker.NullLocator())
    ax.set_xlabel("time per mask (log scale)", color=TEXT2, fontsize=11)
    footer(fig)
    save(fig, out, "05-latency.png")


# ---------------------------------------------------------------- 6. bug card
def bug_card(mins, out, tok_tokens=None):
    # Prefer a readable, real bug: escaped property name on outlines-core.
    def score(m):
        f = m["finding"]
        s = json.dumps(f["schema"])
        return (f["engine"] == "outlines-core", "\\\"" in s, -len(s))

    cand = [m for m in mins if m["finding"]["kind"]["kind"] == "invalid_output"]
    m = max(cand or mins, key=score)
    f = m["finding"]
    fig = canvas()
    kind = f["kind"]
    label = kind["kind"] if kind["kind"] != "disagreement" else kind["verdict"]
    fig.text(0.05, 0.92, f"{f['engine']}", color=COLOR.get(f["engine"], TEXT), fontsize=22, fontweight="bold", va="top")
    fig.text(0.05, 0.86, pretty_kind(label), color=TEXT, fontsize=34, fontweight="bold", va="top")
    fig.text(0.05, 0.775, "Minimal reproduction, written by the shrinker", color=TEXT2, fontsize=14, va="top")
    # schema panel
    fig.patches.append(FancyBboxPatch((0.05, 0.22), 0.43, 0.5, boxstyle="round,pad=0,rounding_size=0.012", transform=fig.transFigure, facecolor=SURFACE2, edgecolor="none", figure=fig))
    fig.text(0.07, 0.69, "schema", color=TEXT2, fontsize=12, va="top")
    schema_txt = json.dumps(f["schema"], indent=2, ensure_ascii=False)
    lines = schema_txt.splitlines()[:14]
    fig.text(0.07, 0.65, "\n".join(lines), color=TEXT, fontsize=12, family=MONO, va="top", linespacing=1.45)
    # path panel
    fig.patches.append(FancyBboxPatch((0.5, 0.22), 0.45, 0.5, boxstyle="round,pad=0,rounding_size=0.012", transform=fig.transFigure, facecolor=SURFACE2, edgecolor="none", figure=fig))
    fig.text(0.52, 0.69, "output the engine's mask accepted", color=TEXT2, fontsize=12, va="top")
    text = f["path_text"].replace("\n", "\\n")
    fig.text(0.52, 0.63, text[:140], color=COLOR.get(f["engine"], TEXT), fontsize=17, family=MONO, va="top", wrap=True)
    reason = ""
    if kind["kind"] == "invalid_output":
        reason = kind["reason"]
    elif kind["kind"] == "disagreement":
        reason = kind["evidence"]
    fig.text(0.52, 0.44, "jsonschema-rs says", color=TEXT2, fontsize=12, va="top")
    fig.text(0.52, 0.40, reason[:110], color=TEXT, fontsize=14, va="top", wrap=True)
    fig.text(0.52, 0.30, f"{m['original_path_len']} -> {len(f['path'])} tokens   ·   {m['original_schema_bytes']} -> {len(json.dumps(f['schema'], separators=(',', ':')))} schema bytes", color=TEXT2, fontsize=12, va="top")
    fig.text(0.05, 0.14, "Ready to file: sieve-df report writes a markdown issue draft for every bug.", color=TEXT2, fontsize=13, va="top")
    footer(fig)
    save(fig, out, "06-bug-card.png")


# ---------------------------------------------------------------- 7. pipeline
def pipeline(out):
    fig = canvas()
    header(fig, "How it works", "From a pile of schemas to a bug report you can file upstream.")
    steps = [
        ("schemas", "Test Suite · JSONSchemaBench\nMCP tools · mutants"),
        ("walks", "boundary-weighted random\ntoken walks over\nevery engine"),
        ("oracles", "contradiction · dead end\nvalidity · crash · hang\nengine disagreement"),
        ("arbitration", "try to finish the output,\nvalidate with\njsonschema-rs"),
        ("shrinker", "minimal schema\n+ token path"),
        ("report", "issue draft per bug\nengine x feature table"),
    ]
    n = len(steps)
    bw, gap = 0.135, 0.0185
    x = 0.05
    for i, (t, d) in enumerate(steps):
        c = ["#338ced", "#e76624", "#00a888", "#d28e05", "#338ced", "#e76624"][i]
        fig.patches.append(FancyBboxPatch((x, 0.36), bw, 0.3, boxstyle="round,pad=0,rounding_size=0.01", transform=fig.transFigure, facecolor=SURFACE2, edgecolor="none", figure=fig))
        fig.patches.append(FancyBboxPatch((x, 0.63), bw, 0.012, boxstyle="square,pad=0", transform=fig.transFigure, facecolor=c, edgecolor="none", figure=fig))
        fig.text(x + 0.012, 0.605, t, color=TEXT, fontsize=16, fontweight="bold", va="top")
        fig.text(x + 0.012, 0.545, d, color=TEXT2, fontsize=10.5, va="top", linespacing=1.5)
        if i < n - 1:
            fig.text(x + bw + gap / 2, 0.51, "›", color=TEXT2, fontsize=24, ha="center", va="center")
        x += bw + gap
    fig.text(0.05, 0.25, "engines:  llguidance · outlines-core (linked Rust crates)   ·   XGrammar · llama.cpp (Python bridges)", color=TEXT2, fontsize=13)
    fig.text(0.05, 0.20, "inputs:  an ungated tokenizer.json, no model weights, no API keys, no cost", color=TEXT2, fontsize=13)
    footer(fig)
    save(fig, out, "07-pipeline.png")


# ---------------------------------------------------------------- 8. terminal
def terminal(run, out):
    base = Path(run).parent
    parts = []
    for cmd, f in (("sieve-df run --engines llguidance,outlines-core,xgrammar --builtin --mutants 4", "run.txt"), ("sieve-df shrink out/run/findings.jsonl --per-group 3", "shrink.txt")):
        fp = base / f
        if fp.exists():
            lines = [re.sub(r"\(/[^)]*/(minimized\.jsonl)\)", r"(out/shrunk/\1)", l.rstrip()) for l in fp.read_text().splitlines() if l.strip()]
            parts.append((cmd, lines[-6:]))
    if not parts:
        return
    fig = canvas()
    rows = sum(1 + len(lines) for _, lines in parts)
    bottom = max(0.1, 0.80 - 0.055 * len(parts) - 0.045 * (rows - len(parts)) - 0.04 * len(parts) - 0.02)
    fig.patches.append(FancyBboxPatch((0.05, bottom), 0.9, 0.9 - bottom, boxstyle="round,pad=0,rounding_size=0.012", transform=fig.transFigure, facecolor="#111111", edgecolor="#2e2e2e", figure=fig))
    for i, c in enumerate(["#ec4647", "#f2a600", "#0aac23"]):
        fig.text(0.07 + i * 0.022, 0.865, "\u25cf", color=c, fontsize=16, va="center")
    fig.text(0.5, 0.865, "sieve-df", color=TEXT2, fontsize=12, ha="center", va="center")
    y = 0.80
    for cmd, lines in parts:
        fig.text(0.07, y, "$ " + cmd, color="#00a888", fontsize=11.5, family=MONO, va="top")
        y -= 0.055
        for l in lines:
            fig.text(0.07, y, l[:112], color=TEXT, fontsize=11.5, family=MONO, va="top")
            y -= 0.045
        y -= 0.04
    footer(fig)
    save(fig, out, "08-terminal.png")


# ---------------------------------------------------------------- square variants
def square_hero(stats, mins, out):
    global W, H
    fig = canvas(10.8, 10.8)
    fig.text(0.07, 0.90, "sieve-df", color=TEXT, fontsize=58, fontweight="bold", va="top")
    fig.text(0.07, 0.775, "Fuzzing the token masks of\nLLM structured-output engines.", color=TEXT, fontsize=24, va="top", linespacing=1.3)
    schemas = max(s["schemas_tested"] for s in stats["engines"].values())
    walks = sum(s["walks"] for s in stats["engines"].values())
    raw = sum(sum(s["by_kind"].values()) for s in stats["engines"].values())
    tiles = [(f"{schemas}", "schemas fuzzed"), (f"{walks:,}", "token walks"), (f"{raw:,}", "raw findings"), (f"{len(mins)}", "minimized bugs")]
    for i, (num, label) in enumerate(tiles):
        x, y = 0.07 + (i % 2) * 0.445, 0.47 - (i // 2) * 0.2
        fig.patches.append(FancyBboxPatch((x, y), 0.415, 0.17, boxstyle="round,pad=0,rounding_size=0.014", transform=fig.transFigure, facecolor=SURFACE2, edgecolor="none", figure=fig))
        fig.text(x + 0.03, y + 0.135, num, color=TEXT, fontsize=40, fontweight="bold", va="top")
        fig.text(x + 0.03, y + 0.03, label, color=TEXT2, fontsize=14, va="bottom")
    engines = [e for e in ENGINES if e in stats["engines"]]
    x = 0.07
    for e in engines:
        fig.text(x, 0.115, "\u25cf", color=COLOR[e], fontsize=15, va="center")
        fig.text(x + 0.022, 0.115, e, color=TEXT, fontsize=12.5, va="center")
        x += 0.022 + 0.0105 * len(e) + 0.035
    fig.text(0.07, 0.045, "github.com/Flotrpy/sieve-df", color=TEXT2, fontsize=12, va="bottom")
    save(fig, out, "square-hero.png")


if __name__ == "__main__":
    run, shrunk, bench, out = sys.argv[1:5]
    Path(out).mkdir(parents=True, exist_ok=True)
    stats, mins, b = load(run, shrunk, bench)
    hero(stats, mins, out)
    by_kind(stats, out)
    heatmap(stats, out)
    shrinker(mins, out)
    latency(b, out, sys.argv[5] if len(sys.argv) > 5 else "synthetic vocabulary")
    bug_card(mins, out)
    pipeline(out)
    terminal(run, out)
    square_hero(stats, mins, out)
