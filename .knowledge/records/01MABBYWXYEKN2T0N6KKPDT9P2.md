---
id: "01MABBYWXYEKN2T0N6KKPDT9P2"
kind: "decision"
summary: "on the open floor the spectrum line fades out within 40 px below its floor, its keyline too; stacked still sinks"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "src/visuals/spectrum/render.rs"
  - "src/visuals/spectrum/state.rs"
  - "src/visuals/render/common.rs"
  - "src/ui/visuals.rs"
  - "docs/design/desk-deltas.md"
spec: "docs/design/desk-deltas.md"
rejected:
  - "soft-limit the depth (compress it with a knee): the line stays drawn in the scope's lane and its shape near the floor bends"
  - "stop it before the lane's top (770), as first asked: the floor (806) is already below 770, so it would mean no sinking at all, i.e. a line cut flat on the floor, which the stacked-layout record rejected"
---

On the owner's report (2026-12-21, from c3d9887): the line's low end (20-40 Hz) sank below the plot's floor and cut diagonally through the scope's bass waves. On the open floor the space under the floor (806 of 1440) is the scope's lane (770-1190), not empty space as under 0.1's stacked plot. There the line, the secondary line and the keyline fade with depth below the floor, smoothly (smoothstep), gone 40 px (of 1440, scaled by the window) down; the scope's loud swings reach up to about 875. Each segment end takes its own depth's weight; the keyline fades by its column's top. The open-floor flag reaches the spectrum the way it reaches the stereometer (VisualsPage::arrange). The fill already stopped at the floor; the afterglow exposes nothing at or below it. Checked on headless captures of the owner's config, River Flows In You at 1:00: before/after in media-src/proto/open-floor-fixes/.
