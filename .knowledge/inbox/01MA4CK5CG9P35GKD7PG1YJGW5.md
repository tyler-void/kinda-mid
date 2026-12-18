---
id: "01MA4CK5CG9P35GKD7PG1YJGW5"
kind: "gotcha"
summary: "spectrum line colour comes from the iced theme's text colour, not the theme palette"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "src/visuals/spectrum/state.rs"
  - "src/visuals/spectrum/render.rs"
symbols:
  - "src/visuals/spectrum/state.rs#visual_params"
---

`visual_params` sets `line_color` from `theme.extended_palette().background.base.text` and the secondary line from `secondary.weak.text`. The iced theme derives those text colours from the background, so on a dark background the main line is near-white whatever the user's theme JSON says.

The spectrum palette (5 heat-ramp stops + "Peak") only colours the fill under the line (and bars, and the peak marker). Fill segments are skipped when both ends of a segment have alpha 0, so a theme with fully transparent ramp stops draws the bare line.

Found while theming the bar to Catppuccin Mocha on 2026-12-18 (upstream v1.20.0 / e8ae3f4): a pink line was impossible through settings alone.
