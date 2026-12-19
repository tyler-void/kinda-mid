---
id: "01MA7C0M1XHK2AMWXVAY2VT3KR"
kind: "decision"
summary: "Layout: the open floor, an arrangement beside row and stacked; stacked stays 0.1"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/ui/visuals.rs"
  - "src/ui/app/windowing.rs"
  - "src/persistence/schema.rs"
  - "src/visuals/halo.rs"
  - "src/visuals/render/shaders/halo.wgsl"
  - "src/visuals/stereometer/render.rs"
  - "src/visuals/stereometer/state.rs"
rejected:
  - "a correlation bar beside the stereometer, as 0.1 has: an engineering readout; on the open floor the reading is the outer arc's tint (an 'arc' correlation-meter side)"
  - "the spectrum layer built like the scope's (a column with a FillPortion(0) spacer): on real captures the spectrum did not draw at all; it spans the window in a plain container, as stacked's top"
---

Desk delta 3 (docs/design/desk-deltas.md), built 2026-12-19 on the owner's go-ahead to build every delta. WindowLayout gains Open ('Open floor'); Arrangement::Open in src/ui/visuals.rs.

- Spectrum: spans the window, its floor at 56% of the height (0.1 stacked: 60%), through the same overflow the stacked layout uses.
- Scope: full width in the bottom 40%, so its baseline sits at 80%, its 8% end fades unchanged.
- Stereometer: a bottom band 330/1440 of the height tall and the full width: in unipolar mode its half-disc's radius is the band's height and it centres itself, so the 330 px radius (in a 1440-px-tall window) needs no aspect arithmetic. Drawn under the scope. Its dots at 42/55 of their alpha; the correlation becomes the outer arc's tint (green toward in-phase, red toward cancelling, alpha 0.10 + 0.22 x |correlation|, 1.2 px), with no bar or labels; 'Arc' is also a correlation-meter side of its own.
- Mouth: halo.wgsl takes its placement as a uniform: 0.1 rows 16%-94%, 66% wide, centred; open floor rows 24%-74%, 40% wide, centred at 56% (under 300 Hz-3 kHz).
- The open floor places only the spectrum, the scope and the stereometer: with any other visual shown it falls back to stacked at 56%.
Checked on headless captures of the owner's config (demo track, Flower In A Hurricane): side-by-sides in media-src/proto/layout/.
