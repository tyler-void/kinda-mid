---
id: "01MA4JMWZWMD95BQBDRM2NWBZS"
kind: "gotcha"
summary: "width_basis is a pixel-scale weight floored at each visual's min width, so small ratios like 3:1 give an even split"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "src/ui/widgets/pane_grid.rs"
  - "src/visuals/registry.rs"
---

`visuals.width_basis` values are compared after `max(basis, min_width, 1)` (`pane_grid::width_basis`), and each visual's `min_width` is 100-300 (the second number in the `visuals!` table in registry.rs). A settings file with `"oscilloscope": 3, "stereometer": 1` therefore splits the row 100 : 100, not 3 : 1.

Found 2026-12-18: the scope looked "cropped" because it got half the row and the stereometer's centred fan left the other half mostly empty. Use pixel-like weights (e.g. 1150 : 570).
