#!/usr/bin/env python3
"""Render the social/dev-post images for sieve-df from real run output.

    sieve-df run    ... --out RUN
    sieve-df shrink RUN/findings.jsonl --out SHRUNK
    sieve-df bench  ... --json BENCH.json
    python3 docs/social/make_images.py RUN SHRUNK BENCH.json OUT_DIR "vocabulary note"

Every number and every headline is computed from those files; nothing is typed in by hand.

Design notes (see docs/social/DESIGN.md): neutral white figure style in the manner of a
journal, a headline that states the key message, numbered figures with captions, direct
labels, one fixed colour per engine from the Okabe-Ito colour-blind-safe palette, light and
dark variants, PNG plus vector SVG/PDF output. Fonts: Inter (system) and JetBrains Mono for
code, from docs/social/fonts (SIL OFL). Needs only matplotlib.
"""
import json
import re
import statistics
import sys
from collections import Counter
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
matplotlib.rcParams["svg.fonttype"] = "path"
matplotlib.rcParams["pdf.fonttype"] = 42
import matplotlib.pyplot as plt
import numpy as np
from matplotlib import font_manager
from matplotlib.colors import LinearSegmentedColormap
from matplotlib.patches import Rectangle

HERE = Path(__file__).parent
for f in list((HERE / "fonts").glob("*.ttf")) + list(Path("/usr/share/fonts/opentype/inter").glob("Inter-*.otf")):
    font_manager.fontManager.addfont(str(f))
SANS, MONO = "Inter", "JetBrains Mono"
SERIF = SANS  # headlines use the same neutral sans as the rest

ENGINES = ["llguidance", "outlines-core", "xgrammar", "llama.cpp"]
THEMES = {
    "light": dict(
        bg="#ffffff", ink="#111111", ink2="#555555", hair="#d9d9d9", panel="#f4f5f7", accent="#c00000",
        engine={"llguidance": "#0072B2", "outlines-core": "#D55E00", "xgrammar": "#009E73", "llama.cpp": "#E69F00"},
        ramp=["#eef4fa", "#b9d4ea", "#6aa6d1", "#0072B2", "#00436b"], term_bg="#14161a", term_fg="#ececec", term_dim="#8d9097",
    ),
    "dark": dict(
        bg="#191919", ink="#efefef", ink2="#a3a3a3", hair="#333333", panel="#242424", accent="#ff6b6b",
        engine={"llguidance": "#338ced", "outlines-core": "#e76624", "xgrammar": "#00a888", "llama.cpp": "#d28e05"},
        ramp=["#242424", "#1b3f6e", "#255f9f", "#338ced", "#a9d2f8"], term_bg="#101010", term_fg="#efefef", term_dim="#8a8a85",
    ),
}
T = THEMES["light"]
DPI = 200


# ------------------------------------------------------------------ primitives
def canvas(w=16, h=9):
    return plt.figure(figsize=(w, h), dpi=DPI, facecolor=T["bg"])


def txt(fig, x, y, s, size=12, color=None, family=SANS, weight="normal", ha="left", va="baseline", style="normal", **kw):
    return fig.text(x, y, s, fontsize=size, color=color or T["ink"], family=family, fontweight=weight, ha=ha, va=va, fontstyle=style, **kw)


FIG = {"n": 0}


def frame(fig, kicker, headline, sub=None, source=None, wide=True):
    """Journal-style furniture: figure label, a headline stating the key message, a subtitle,
    and a caption line at the bottom (what is plotted and where it comes from)."""
    m = 0.06
    FIG["n"] += 1
    txt(fig, m, 0.915, f"Figure {FIG['n']}", size=11, color=T["ink"], weight="semibold")
    txt(fig, m + 0.058, 0.915, kicker, size=11, color=T["ink2"])
    txt(fig, m, 0.845, headline, size=27 if wide else 24, weight="semibold", va="center", linespacing=1.15)
    if sub:
        txt(fig, m, 0.778, sub, size=13.5, color=T["ink2"])
    fig.add_artist(plt.Line2D([m, 1 - m], [0.075, 0.075], color=T["hair"], lw=1, transform=fig.transFigure))
    if source:
        txt(fig, m, 0.045, source, size=9.5, color=T["ink2"], va="center")
    txt(fig, 1 - m, 0.045, "sieve-df", size=10.5, color=T["ink2"], weight="semibold", ha="right", va="center")


def style_axes(ax, grid="x"):
    ax.set_facecolor(T["bg"])
    for name, sp in ax.spines.items():
        sp.set_visible(name == "bottom")
        sp.set_color(T["ink"])
        sp.set_linewidth(1)
    ax.tick_params(colors=T["ink2"], length=4, width=1, labelsize=10.5)
    ax.tick_params(axis="y", length=0)
    ax.grid(axis=grid, color=T["hair"], linewidth=0.8)
    ax.set_axisbelow(True)


def save(fig, out, name):
    p = Path(out) / name
    fig.savefig(p, facecolor=T["bg"], dpi=DPI)
    vec = Path(out) / "vector"
    vec.mkdir(exist_ok=True)
    for ext in ("svg", "pdf"):
        fig.savefig(vec / (p.stem + "." + ext), facecolor=T["bg"])
    plt.close(fig)
    print("wrote", p)


def kind_label(f):
    k = f["kind"]
    return k["verdict"].replace("_", " ") if k["kind"] == "disagreement" else k["kind"].replace("_", " ")


def totals(stats):
    s = stats["engines"]
    return (
        max(e["schemas_tested"] for e in s.values()),
        sum(e["walks"] for e in s.values()),
        sum(sum(e["by_kind"].values()) for e in s.values()),
    )


# ------------------------------------------------------------------ 1. hero
def hero(stats, mins, out, note):
    fig = canvas()
    schemas, walks, raw = totals(stats)
    engines = [e for e in ENGINES if e in stats["engines"]]
    txt(fig, 0.06, 0.915, "Open source  ·  Rust  ·  MIT license", size=11, color=T["ink2"])
    txt(fig, 0.06, 0.745, "sieve-df", size=80, weight="bold")
    txt(fig, 0.06, 0.615, "A fuzzer for the token masks of LLM structured-output engines", size=23, weight="medium")
    txt(fig, 0.06, 0.56, "No model weights: a tokenizer.json, random token walks, and jsonschema-rs as the judge.", size=13.5, color=T["ink2"])
    # ledger
    cols = [("engine", 0.06, "left"), ("walks", 0.40, "right"), ("raw findings", 0.53, "right"), ("invalid outputs", 0.68, "right"), ("too strict", 0.80, "right"), ("too loose", 0.92, "right")]
    y0 = 0.44
    for name, x, ha in cols:
        txt(fig, x, y0, name, size=11, color=T["ink2"], weight="semibold", ha=ha)
    fig.add_artist(plt.Line2D([0.06, 0.94], [y0 - 0.018, y0 - 0.018], color=T["ink"], lw=1.2, transform=fig.transFigure))
    for i, e in enumerate(engines):
        s = stats["engines"][e]
        y = y0 - 0.075 - i * 0.07
        fig.add_artist(Rectangle((0.06, y - 0.009), 0.009, 0.018 * 16 / 9, color=T["engine"][e], transform=fig.transFigure))
        txt(fig, 0.077, y, e, size=14, weight="medium", va="center")
        vals = [s["walks"], sum(s["by_kind"].values()), s["by_kind"].get("invalid_output", 0), s["by_kind"].get("too_strict", 0), s["by_kind"].get("too_loose", 0)]
        for (name, x, ha), v in zip(cols[1:], vals):
            txt(fig, x, y, f"{v:,}", size=14.5, ha=ha, va="center", color=T["ink"] if v else T["ink2"])
        fig.add_artist(plt.Line2D([0.06, 0.94], [y - 0.035, y - 0.035], color=T["hair"], lw=0.9, transform=fig.transFigure))
    txt(fig, 0.06, 0.072, f"{schemas} schemas · {walks:,} walks · {raw:,} raw findings · {len(mins)} minimized bugs", size=10.5, color=T["ink2"], va="center")
    txt(fig, 0.94, 0.072, "github.com/Flotrpy/sieve-df", size=10.5, color=T["ink2"], ha="right", va="center")
    save(fig, out, "01-hero.png")


# ------------------------------------------------------------------ 2. findings by verdict (small multiples)
def by_kind(stats, out):
    engines = [e for e in ENGINES if e in stats["engines"]]
    kinds = ["too_strict", "too_loose", "invalid_output", "hang", "contradiction", "dead_end", "crash"]
    present = [k for k in kinds if any(stats["engines"][e]["by_kind"].get(k, 0) for e in engines)]
    inv = {e: stats["engines"][e]["by_kind"].get("invalid_output", 0) for e in engines}
    parts = ", ".join(f"{e} {inv[e]}" for e in sorted(engines, key=lambda e: -inv[e]))
    fig = canvas()
    frame(fig, "findings by verdict", f"Invalid outputs: {parts}", "Distinct raw findings per oracle verdict. Same schemas, same walks for every engine.", "Source: sieve-df run on the bundled schemas and 4 mutants each, synthetic vocabulary.")
    xmax = max(stats["engines"][e]["by_kind"].get(k, 0) for e in engines for k in present)
    n = len(engines)
    gutter, gap = 0.125, 0.035
    width = (0.88 - gutter - gap * (n - 1)) / n  # identical widths: bar lengths are comparable across panels
    for j, e in enumerate(engines):
        ax = fig.add_axes([0.06 + gutter + j * (width + gap), 0.13, width, 0.56])
        style_axes(ax)
        vals = [stats["engines"][e]["by_kind"].get(k, 0) for k in present]
        ys = np.arange(len(present))
        ax.barh(ys, vals, height=0.58, color=T["engine"][e], zorder=3)
        for y, v in zip(ys, vals):
            ax.text(v + xmax * 0.02, y, f"{v}", va="center", fontsize=11.5, color=T["ink"] if v else T["ink2"])
        ax.set_xlim(0, xmax * 1.18)
        ax.set_ylim(len(present) - 0.5, -0.5)
        ax.set_xticks([])
        ax.grid(False)
        ax.set_yticks(ys if j == 0 else [])
        if j == 0:
            ax.set_yticklabels([k.replace("_", " ") for k in present], fontsize=12, color=T["ink"])
        ax.set_title(f"{'ABCD'[j]}   {e}", loc="left", fontsize=13.5, fontweight="semibold", color=T["ink"], pad=12, family=SANS)
        ax.axvline(0, color=T["ink"], lw=1)
    save(fig, out, "02-findings-by-verdict.png")


# ------------------------------------------------------------------ 3. heatmap
def heatmap(stats, out):
    engines = [e for e in ENGINES if e in stats["engines"]]
    schemas, _, _ = totals(stats)
    seen = Counter()
    for e in engines:
        for f, c in stats["engines"][e]["by_feature"].items():
            seen[f] = max(seen[f], c["tested"])
    feats = [f for f, n in seen.items() if 10 <= n <= 0.75 * schemas and f != "type_other"]

    def rate(e, f):
        c = stats["engines"][e]["by_feature"].get(f, {"tested": 0, "findings": 0})
        return c["findings"] / c["tested"] if c["tested"] else 0.0

    feats = sorted(feats, key=lambda f: -max(rate(e, f) for e in engines))[:9]
    mat = np.array([[rate(e, f) for e in engines] for f in feats])
    tested = np.array([[stats["engines"][e]["by_feature"].get(f, {}).get("tested", 0) for e in engines] for f in feats])
    i, j = np.unravel_index(mat.argmax(), mat.shape)
    fig = canvas()
    frame(fig, "findings per schema by feature", f"{engines[j]} fails hardest on {feats[i].replace('_', ' ')}: {mat[i, j]:.0f} findings per schema", "Raw findings divided by schemas tested. Features present in over 75% of schemas are left out.", "Source: sieve-df run, synthetic vocabulary. n = schemas tested.")
    ax = fig.add_axes([0.19, 0.12, 0.75, 0.56])
    ax.set_facecolor(T["bg"])
    cmap = LinearSegmentedColormap.from_list("seq", T["ramp"])
    ax.imshow(mat, cmap=cmap, aspect="auto", vmin=0, vmax=mat.max())
    for a in range(mat.shape[0]):
        for b in range(mat.shape[1]):
            frac = mat[a, b] / mat.max()
            on_dark = frac > 0.55 if T is THEMES["light"] else frac > 0.62
            col = "#ffffff" if (T is THEMES["light"] and on_dark) else (T["ink"] if T is THEMES["light"] else ("#101010" if on_dark else T["ink"]))
            ax.text(b, a - 0.07, f"{mat[a, b]:.1f}", ha="center", va="center", fontsize=14, fontweight="semibold", color=col)
            ax.text(b, a + 0.3, f"n={tested[a, b]}", ha="center", va="center", fontsize=8.5, color=col, alpha=0.75)
    ax.set_xticks(range(len(engines)))
    ax.set_xticklabels(engines, fontsize=12.5, color=T["ink"], fontweight="medium")
    ax.xaxis.tick_top()
    ax.set_yticks(range(len(feats)))
    ax.set_yticklabels([f.replace("_", " ") for f in feats], fontsize=11.5, color=T["ink"])
    ax.tick_params(length=0, pad=8)
    for s in ax.spines.values():
        s.set_visible(False)
    for k in np.arange(-0.5, mat.shape[1], 1):
        ax.axvline(k, color=T["bg"], lw=3)
    for k in np.arange(-0.5, mat.shape[0], 1):
        ax.axhline(k, color=T["bg"], lw=3)
    save(fig, out, "03-feature-heatmap.png")


# ------------------------------------------------------------------ 4. shrinker
def shrinker(mins, out):
    def size(m):
        return max(1, len(json.dumps(m["finding"]["schema"], separators=(",", ":"))))

    ratios = [m["original_schema_bytes"] / size(m) for m in mins]
    paths = [(m["original_path_len"], len(m["finding"]["path"])) for m in mins]
    rows = sorted(mins, key=lambda m: -(m["original_schema_bytes"] - size(m)))[:14]
    fig = canvas()
    frame(fig, "test-case reduction", f"Median schema {statistics.median(ratios):.1f}x smaller after minimization", f"{len(mins)} bugs. Token paths shrink too: median {statistics.median(a for a, _ in paths):.0f} to {statistics.median(b for _, b in paths):.0f} tokens.", "Source: sieve-df shrink. Filled dot = minimized schema, ring = original. Top 14 by bytes saved.")
    ax = fig.add_axes([0.25, 0.12, 0.69, 0.56])
    style_axes(ax)
    ax.set_xscale("log")
    for i, m in enumerate(rows):
        a, b = m["original_schema_bytes"], size(m)
        c = T["engine"].get(m["finding"]["engine"], T["ink2"])
        ax.plot([b, a], [i, i], color=c, lw=2.2, alpha=0.5, solid_capstyle="round", zorder=2)
        ax.scatter([a], [i], s=60, color=T["bg"], edgecolor=c, linewidth=1.8, zorder=3)
        ax.scatter([b], [i], s=60, color=c, zorder=4)
        ax.text(a * 1.08, i, f"{a / b:.0f}x", va="center", fontsize=10, color=T["ink2"])
    ax.set_yticks(range(len(rows)))
    ax.set_yticklabels([f"{m['finding']['engine']}  {kind_label(m['finding'])}" for m in rows], fontsize=10.5, color=T["ink"])
    ax.set_ylim(len(rows) - 0.5, -0.5)
    ax.xaxis.set_major_locator(matplotlib.ticker.FixedLocator([20, 50, 100, 200, 400, 800]))
    ax.xaxis.set_major_formatter(matplotlib.ticker.FuncFormatter(lambda v, _: f"{int(v)} B"))
    ax.xaxis.set_minor_locator(matplotlib.ticker.NullLocator())
    ax.set_xlim(min(size(m) for m in rows) / 1.3, max(m["original_schema_bytes"] for m in rows) * 1.5)
    save(fig, out, "04-shrinker.png")


# ------------------------------------------------------------------ 5. latency
def fmt_us(v):
    if v >= 1000:
        return f"{v / 1000:.1f} ms"
    return f"{v:.1f} µs" if v < 10 else f"{v:,.0f} µs"


def latency(bench, out, note):
    engines = sorted([e for e in ENGINES if e in bench], key=lambda e: bench[e]["mask_us_p50"])
    fast, slow = engines[0], engines[-1]
    fig = canvas()
    frame(fig, "mask latency", f"Median time per mask: {fmt_us(bench[fast]['mask_us_p50'])} for {fast}, {fmt_us(bench[slow]['mask_us_p50'])} for {slow}", "Median (dot) and 95th percentile (ring) time to compute one token mask. Log scale.", f"Source: sieve-df bench, {note}. {slow} runs through a Python bridge.")
    ax = fig.add_axes([0.19, 0.13, 0.75, 0.52])
    style_axes(ax)
    ax.set_xscale("log")
    for i, e in enumerate(engines):
        p50, p95 = bench[e]["mask_us_p50"], bench[e]["mask_us_p95"]
        c = T["engine"][e]
        ax.plot([p50, p95], [i, i], color=c, lw=3, alpha=0.5, solid_capstyle="round", zorder=2)
        ax.scatter([p95], [i], s=90, color=T["bg"], edgecolor=c, linewidth=2.2, zorder=3)
        ax.scatter([p50], [i], s=150, color=c, zorder=4)
        ax.text(p95 * 1.4, i, f"{fmt_us(p50)}  ·  p95 {fmt_us(p95)}", va="center", fontsize=11.5, color=T["ink"])
    ax.set_yticks(range(len(engines)))
    ax.set_yticklabels(engines, fontsize=13, color=T["ink"], fontweight="medium")
    ax.set_ylim(len(engines) - 0.5, -0.5)
    ax.xaxis.set_major_locator(matplotlib.ticker.FixedLocator([1, 10, 100, 1e3, 1e4, 1e5]))
    ax.xaxis.set_major_formatter(matplotlib.ticker.FuncFormatter(lambda v, _: f"{v:g} µs" if v < 1e3 else f"{v / 1e3:g} ms"))
    ax.xaxis.set_minor_locator(matplotlib.ticker.NullLocator())
    ax.set_xlim(min(bench[e]["mask_us_p50"] for e in engines) / 3, max(bench[e]["mask_us_p95"] for e in engines) * 30)
    save(fig, out, "05-latency.png")


# ------------------------------------------------------------------ 6. bug card
def bug_card(mins, out):
    def score(m):
        f = m["finding"]
        return (f["engine"] == "outlines-core", '\\"' in json.dumps(f["schema"]), -len(json.dumps(f["schema"])))

    cand = [m for m in mins if m["finding"]["kind"]["kind"] == "invalid_output"]
    m = max(cand or mins, key=score)
    f = m["finding"]
    kind = f["kind"]
    reason = kind.get("reason") or kind.get("evidence") or ""
    fig = canvas()
    frame(fig, f"{f['engine']}  ·  {kind_label(f)}", "One minimal reproduction, found and reduced automatically", f"{m['original_path_len']} tokens and {m['original_schema_bytes']} schema bytes reduced to {len(f['path'])} tokens and {len(json.dumps(f['schema'], separators=(',', ':')))} bytes.", "Source: sieve-df shrink. Every bug gets a markdown issue draft like this one.")
    # left panel: schema
    fig.add_artist(Rectangle((0.06, 0.12), 0.42, 0.56, color=T["panel"], transform=fig.transFigure))
    txt(fig, 0.078, 0.655, "Schema", size=11, color=T["ink2"], weight="semibold")
    lines = json.dumps(f["schema"], indent=2, ensure_ascii=False).splitlines()[:15]
    txt(fig, 0.078, 0.625, "\n".join(lines), size=11.5, family=MONO, va="top", linespacing=1.5)
    # right panel: output with the offending character marked
    fig.add_artist(Rectangle((0.52, 0.12), 0.42, 0.56, color=T["panel"], transform=fig.transFigure))
    txt(fig, 0.538, 0.655, "Output the mask accepted", size=11, color=T["ink2"], weight="semibold")
    out_text = f["path_text"].replace("\n", "\\n")
    mm = re.search(r"column (\d+)", reason)
    col = int(mm.group(1)) - 1 if mm and "\\n" not in out_text[: int(mm.group(1))] else None
    size_pt, x0, y0 = 17, 0.538, 0.585
    txt(fig, x0, y0, out_text[:46], size=size_pt, family=MONO, va="baseline")
    if col is not None and col < 46:
        cw = 0.0107 * size_pt / 17 * 0.6 / 0.6  # advance of one mono glyph in figure coords at this size
        cw = size_pt * 0.6 / 72 / 16
        fig.add_artist(plt.Line2D([x0 + col * cw, x0 + (col + 1) * cw], [y0 - 0.012, y0 - 0.012], color=T["accent"], lw=3, transform=fig.transFigure))
    txt(fig, 0.538, 0.47, "jsonschema-rs says", size=11, color=T["ink2"], weight="semibold")
    txt(fig, 0.538, 0.435, "\n".join(re.findall(r".{1,44}(?:\s|$)", reason))[:200] or "", size=14, va="top", color=T["ink"], linespacing=1.4)
    txt(fig, 0.538, 0.22, "The mask allowed EOS, so the engine considers this\ndocument complete. The reference validator disagrees.", size=11.5, color=T["ink2"], va="top", linespacing=1.5)
    save(fig, out, "06-bug-card.png")


# ------------------------------------------------------------------ 7. pipeline
def pipeline(out):
    fig = canvas()
    frame(fig, "how it works", "From a pile of schemas to a bug report you can file upstream", "Six steps, all offline, no model weights.", "Engines: llguidance and outlines-core are linked Rust crates; XGrammar and llama.cpp run through Python bridges.")
    steps = [
        ("Schemas", "JSON Schema Test Suite, JSONSchemaBench, MCP tools, plus a mutator"),
        ("Walks", "Boundary-weighted random token walks over every engine"),
        ("Oracles", "Contradiction, dead end, validity, crash, hang"),
        ("Arbitration", "Engines disagree on a token? Finish the output and validate it"),
        ("Shrinker", "Cut each bug to a minimal schema and token path"),
        ("Report", "A markdown issue draft per bug and an engine by feature table"),
    ]
    n = len(steps)
    w = 0.88 / n
    for i, (t, d) in enumerate(steps):
        x = 0.06 + i * w
        fig.add_artist(plt.Line2D([x, x + w - 0.014], [0.62, 0.62], color=T["ink"], lw=1.4, transform=fig.transFigure))
        txt(fig, x, 0.575, f"{i + 1}", size=12, color=T["ink2"], weight="semibold")
        txt(fig, x, 0.515, t, size=18, weight="semibold", va="center")
        txt(fig, x, 0.46, "\n".join(re.findall(r".{1,22}(?:\s|$)", d)), size=11, color=T["ink2"], va="top", linespacing=1.55)
    save(fig, out, "07-pipeline.png")


# ------------------------------------------------------------------ 8. terminal
def terminal(run, out):
    base = Path(run).parent
    blocks = []
    for cmd, f in (("sieve-df run --engines llguidance,outlines-core,xgrammar --builtin --mutants 4", "run.txt"), ("sieve-df shrink out/run/findings.jsonl --per-group 3", "shrink.txt")):
        fp = base / f
        if fp.exists():
            lines = [re.sub(r"\(/[^)]*/(minimized\.jsonl)\)", r"(out/shrunk/\1)", l.rstrip()) for l in fp.read_text().splitlines() if l.strip()]
            blocks.append((cmd, lines[-6:]))
    if not blocks:
        return
    fig = canvas()
    frame(fig, "real output", "What a run looks like", "Unedited output from the same run as the other figures (one long path shortened).", "Caption: terminal output of sieve-df run followed by sieve-df shrink.")
    rows = sum(2 + len(b[1]) for b in blocks)
    h = 0.05 + rows * 0.046
    top = 0.70
    fig.add_artist(Rectangle((0.06, top - h), 0.88, h, color=T["term_bg"], transform=fig.transFigure))
    y = top - 0.045
    for cmd, lines in blocks:
        txt(fig, 0.08, y, "$ ", size=11.5, family=MONO, color=T["engine"]["xgrammar"] if T is THEMES["dark"] else "#3ddc97", weight="medium", va="center")
        txt(fig, 0.095, y, cmd, size=11.5, family=MONO, color=T["term_fg"], weight="medium", va="center")
        y -= 0.046
        for l in lines:
            txt(fig, 0.08, y, l[:104], size=11.5, family=MONO, color=T["term_dim"] if l.startswith("engine") else T["term_fg"], va="center")
            y -= 0.046
        y -= 0.046
    save(fig, out, "08-terminal.png")


# ------------------------------------------------------------------ 9. square
def square(stats, mins, out):
    fig = canvas(10.8, 10.8)
    schemas, walks, raw = totals(stats)
    engines = [e for e in ENGINES if e in stats["engines"]]
    txt(fig, 0.08, 0.93, "Open source  ·  Rust  ·  MIT license", size=11, color=T["ink2"])
    txt(fig, 0.08, 0.80, "sieve-df", size=66, weight="bold")
    txt(fig, 0.08, 0.71, "A fuzzer for the token masks\nof LLM structured-output engines", size=22, weight="medium", va="top", linespacing=1.3)
    y = 0.50
    for label, val in (("schemas", schemas), ("token walks", walks), ("raw findings", raw), ("minimized bugs", len(mins))):
        fig.add_artist(plt.Line2D([0.08, 0.92], [y + 0.035, y + 0.035], color=T["hair"], lw=1, transform=fig.transFigure))
        txt(fig, 0.08, y, label, size=14, color=T["ink2"], va="center")
        txt(fig, 0.92, y, f"{val:,}", size=26, weight="semibold", ha="right", va="center")
        y -= 0.085
    fig.add_artist(plt.Line2D([0.08, 0.92], [y + 0.035, y + 0.035], color=T["hair"], lw=1, transform=fig.transFigure))
    x = 0.08
    for e in engines:
        fig.add_artist(Rectangle((x, 0.108), 0.014, 0.014, color=T["engine"][e], transform=fig.transFigure))
        txt(fig, x + 0.022, 0.115, e, size=12.5, va="center")
        x += 0.022 + 0.0105 * len(e) + 0.035
    txt(fig, 0.08, 0.05, "github.com/Flotrpy/sieve-df", size=11, color=T["ink2"], va="center")
    save(fig, out, "square-hero.png")


def write_alt(stats, mins, bench, out):
    schemas, walks, raw = totals(stats)
    engines = [e for e in ENGINES if e in stats["engines"]]
    inv = ", ".join(f"{e} {stats['engines'][e]['by_kind'].get('invalid_output', 0)}" for e in engines)
    lat = ", ".join(f"{e} {fmt_us(bench[e]['mask_us_p50'])}" for e in ENGINES if e in bench)
    lines = [
        "# Alt text",
        "",
        "Plain-language descriptions for screen readers and for post alt-text fields.",
        "",
        f"- `01-hero.png`: Title card for sieve-df, a fuzzer for LLM structured-output engines, with a table of {schemas} schemas, {walks:,} walks, {raw:,} raw findings and {len(mins)} minimized bugs split by engine ({', '.join(engines)}).",
        f"- `02-findings-by-verdict.png`: Three bar panels, one per engine, counting findings by verdict. Invalid outputs: {inv}.",
        "- `03-feature-heatmap.png`: Heatmap of findings per schema for nine JSON Schema features across the engines; darker blue means more findings.",
        f"- `04-shrinker.png`: Dot plot of schema size before and after minimization for the 14 bugs that shrank most; {len(mins)} bugs were minimized in total.",
        f"- `05-latency.png`: Dot plot of median and 95th-percentile mask computation time per engine on a log scale. Medians: {lat}.",
        "- `06-bug-card.png`: A minimal JSON Schema next to the output an engine's mask accepted, with the character the reference validator rejects underlined.",
        "- `07-pipeline.png`: Six numbered steps: schemas, walks, oracles, arbitration, shrinker, report.",
        "- `08-terminal.png`: Terminal output of a sieve-df run and shrink command with the per-engine result table.",
        "- `square-hero.png`: Square version of the title card with the headline counts.",
    ]
    (Path(out) / "ALT.md").write_text("\n".join(lines) + "\n")


def render_all(theme, run, shrunk, bench, out, note):
    global T
    T = THEMES[theme]
    FIG['n'] = 0
    Path(out).mkdir(parents=True, exist_ok=True)
    stats = json.load(open(Path(run) / "stats.json"))
    mins = [json.loads(l) for l in open(Path(shrunk) / "minimized.jsonl") if l.strip()]
    b = json.load(open(bench))
    hero(stats, mins, out, note)
    by_kind(stats, out)
    heatmap(stats, out)
    shrinker(mins, out)
    latency(b, out, note)
    bug_card(mins, out)
    pipeline(out)
    terminal(run, out)
    square(stats, mins, out)
    if theme == "light":
        write_alt(stats, mins, b, out)


if __name__ == "__main__":
    run, shrunk, bench, out = sys.argv[1:5]
    note = sys.argv[5] if len(sys.argv) > 5 else "synthetic vocabulary"
    render_all("light", run, shrunk, bench, out, note)
    render_all("dark", run, shrunk, bench, str(Path(out) / "dark"), note)
