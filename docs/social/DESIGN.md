# Design notes for the social images

The images follow published data-visualization guidance rather than a generic "dark dashboard"
look. What was taken from where:

| Principle | Applied as | Source |
|---|---|---|
| Use charts to highlight important information; prefer common chart types; keep charts consistent across a set | bars, dot plots, one table-style heatmap; one fixed colour per engine on every image | [Apple HIG, Charting data](https://developer.apple.com/design/human-interface-guidelines/charting-data) |
| Customize typography and graphical elements rather than accept defaults | serif headlines (Newsreader), monospaced data (JetBrains Mono), UI text in Inter | [Material, Data visualization](https://material.io/design/communication/data-visualization.html) |
| Do not rely on colour alone; marks should reach 3:1 contrast against the surface | every engine is named by a direct label next to its marks, never only by colour; palette checked for colour-blind separation | [Atlassian](https://atlassian.design/foundations/color/data-visualization-color), [GitLab Pajamas](https://design.gitlab.com/data-visualization/color) |
| A narrative title and annotation make a chart legible to a wide audience; add clarity, do not just strip | every headline states the finding in words and is computed from the data; a source line sits under each chart | Burn-Murdoch (FT), via [GIJN](https://gijn.org/resource/document-of-the-day-visual-vocabulary/) and the [EU data visualisation guide](https://data.europa.eu/apps/data-visualisation-guide/text-annotation-stories) |

## What was deliberately avoided

Neon-on-black gradients, grids of identical stat cards, emoji, traffic-light window chrome,
centred everything, legends floating above the chart, and decorative gradients. Layout is
left-aligned on a warm paper background with hairline rules, one accent per series, and a
consistent kicker / headline / subhead / source frame.

## Colour

Four categorical slots (blue, orange, aqua, yellow) in fixed order, checked with the
palette validator (colour-blind separation and contrast against the paper and dark surfaces).
The light-mode orange, aqua and yellow fall below 3:1 against paper, which is why every mark
carries a visible direct label. The heatmap uses a single blue ramp (sequential).
