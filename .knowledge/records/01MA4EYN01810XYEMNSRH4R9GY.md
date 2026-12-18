---
id: "01MA4EYN01810XYEMNSRH4R9GY"
kind: "decision"
summary: "stacked main-window layout: spectrum full width on top, the other visuals in the pane grid below"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "src/ui/visuals.rs"
  - "src/ui/app/windowing.rs"
  - "src/ui/app/sync.rs"
  - "src/ui/config.rs"
  - "src/persistence/schema.rs"
rejected:
  - "a general nested pane-grid (rows of rows): far more code for one arrangement the owner wanted"
  - "a separate spectrum window: two windows to place and keep together"
  - "a draggable horizontal divider: a percentage slider in config is enough for now"
---

`main_window.layout` is `row` (upstream: every visual side by side) or `stacked`. Stacked takes the spectrum out of the pane grid and puts it full width on top, at `main_window.spectrum_share` percent of the height (20-85, default 60); the remaining visuals keep the pane grid, so they can still be resized and reordered among themselves. Without a shown spectrum, stacked looks like row. The bar is always a row.

`VisualsPage::arrange` splits the shown slots; it runs after `show_slots` and after every settings change, so toggling visuals, popping one out, or switching bar mode re-splits. `PaneMoved` indices count within the grid, not all shown visuals.

Both fields are written only when they differ from the default, so settings files stay the same for anyone not using them. The window-resize handler now updates only width and height; it used to rebuild `MainWindowSettings` from those two, which would have reset the layout on every resize.

Why: the owner wanted Easy Effects' arrangement (spectrum above, scope and stereometer beneath) in one window placed next to the playing app.
