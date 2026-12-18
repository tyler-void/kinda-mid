---
id: "01MA4JMWWM6F7CM9H9B0JGC6FJ"
kind: "decision"
summary: "stacked layout: the spectrum spans the window behind the pane-grid row, its floor on the border, so nothing is cut"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "src/ui/visuals.rs"
  - "src/ui/app/windowing.rs"
  - "src/ui/app/sync.rs"
  - "src/ui/config.rs"
  - "src/persistence/schema.rs"
  - "src/visuals/spectrum/state.rs"
  - "src/visuals/spectrum/render.rs"
  - "src/visuals/oscilloscope/render.rs"
supersedes: "01MA4EYN01810XYEMNSRH4R9GY"
rejected:
  - "a general nested pane-grid (rows of rows): far more code for one arrangement the owner wanted"
  - "a separate spectrum window: two windows to place and keep together"
  - "the spectrum stopping at the border (first version): hard pane edges, and dips cut flat on the floor"
  - "stretching the whole plot down behind the row: moved the floor off the border"
---

`main_window.layout` is `row` (upstream: every visual side by side) or `stacked`. Stacked takes the spectrum out of the pane grid; the remaining visuals keep the pane grid in the bottom `100 - spectrum_share` percent (default share 60, range 20-85), so they can still be resized and reordered among themselves. Without a shown spectrum, stacked looks like row; the bar is always a row.

The owner asked for no walls between visuals: things bleed into each other. So in stacked mode:
- The spectrum widget spans the **whole window**, under the row (an iced `stack`). Its plot (levels, grid, peak label, hover) is the top `spectrum_share`: `SpectrumState::set_overflow` sets `plot_fraction`, `plot_bounds` gives the plot on screen, and only the GPU primitive gets the full widget. The floor sits exactly on the border; the curve may sink below it into the row, and its fill stops at the floor.
- The spectrum's fill fades to transparent at the floor and its grid lines fade out over the plot's lower 45% (`GRID_FADE`), so the plot has no bottom edge.
- The oscilloscope trace dissolves over the last 8% at each end (`extend_filled_line_faded`) instead of stopping at its pane's edge.

`VisualsPage::arrange` splits the shown slots and sets the overflow; it runs after `show_slots` and after every settings change. `PaneMoved` indices count within the grid. `layout`, `spectrum_share` and `backdrop` are written only when they differ from the default. The window-resize handler updates only width and height (it used to rebuild `MainWindowSettings` and would have reset the layout).
