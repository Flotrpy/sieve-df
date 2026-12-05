# Design notes for the social images

The figures are styled like journal figures, not like a product dashboard: white background,
neutral sans-serif type, thin axes, numbered figures with a one-line caption, and a headline that
states the key message. The layout rules come from published guidance:

| Principle | Applied as | Source |
|---|---|---|
| Define the central message first; keep elements few; use a clear reading direction | one message per figure, written as the headline and computed from the data; left to right, top to bottom; nine heatmap rows, not thirty | [Ten simple rules for designing graphical abstracts, PLOS Comput Biol 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC10833524/) (rules 1, 5, 6) |
| Choose chart types readable in a short viewing time (bars, simple dot plots); keep charts simple | bar panels, dot plots, one heatmap | same article, rule 3; [Apple HIG, Charting data](https://developer.apple.com/design/human-interface-guidelines/charting-data) |
| Sequential data: one hue in varying saturation; qualitative data: vary the hue; keep the colour code consistent across figures; use colour sparingly | one blue ramp for the heatmap; one fixed Okabe-Ito colour per engine on every figure | same article, rule 8 |
| Do not rely on colour alone; check contrast; make colour accessible to colour-blind viewers | engines are always named next to their marks; Okabe-Ito palette checked for colour-blind separation; body text is at least 7:1 on white | same article, rule 8; [Atlassian](https://atlassian.design/foundations/color/data-visualization-color), [GitLab Pajamas](https://design.gitlab.com/data-visualization/color) |
| Concise labels without jargon; integrate text and visuals; label ambiguous marks | short captions, panel letters A, B, C, units on every axis tick | same article, rule 7 |
| Keep a consistent visual style and annotations; fix missing annotations | one frame (figure number, headline, subtitle, caption) on every figure | same article, introduction (Hullman and Bach); [Material, Data visualization](https://material.io/design/communication/data-visualization.html) |
| Use vector graphics, avoid compression, keep high resolution; provide alt text and describe figures in text | PNG at 3200 px plus SVG and PDF in `docs/images/vector/`; `docs/images/ALT.md` | same article, rules 8 and 9 |
| Match the target format: square for small previews, landscape for first figures | 16:9 figures and one square card | same article, rule 4 |

The article is about graphical abstracts, not plots in general, so rules about axes, error bars
and sample sizes are not drawn from it. Where a rule is not in the article (value labels,
log-scale ticks), it is ordinary chart practice, not a citation.

## What was removed from the earlier version

The cream background, serif headlines and terracotta accent (they read as one specific product's
styling), mono kickers, the rounded-card look, and headline claims that sounded bigger than the
data (a "41,581x faster" ratio of two medians was replaced by the two medians).

## Colour

Engines use the Okabe-Ito colours (blue, vermillion, bluish green, orange). The palette passes
the colour-blind separation and lightness checks; orange is below 3:1 on white, which is why
every mark carries a direct label. The dark variant uses a separately checked set.
