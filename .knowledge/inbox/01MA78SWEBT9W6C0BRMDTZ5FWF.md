---
id: "01MA78SWEBT9W6C0BRMDTZ5FWF"
kind: "decision"
summary: "Keyline: a crust shadow drawn as the union of a line's stroke, one span per pixel column, sized by the window"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/render/common.rs"
  - "src/visuals/spectrum/render.rs"
  - "src/visuals/spectrum/state.rs"
  - "src/visuals/oscilloscope/render.rs"
  - "src/visuals/oscilloscope/state.rs"
  - "src/visuals/registry.rs"
  - "src/ui/app/windowing.rs"
  - "src/ui/app/message.rs"
  - "src/persistence/visuals.rs"
rejected:
  - "one quad per segment, as the lines themselves are drawn: under 0.1's scope (each column's extremes, zig-zagging) the quads stack several deep and a 55% shadow composites at 80-96% (rasterised with sdf.wgsl's coverage on the demo track); the spectrum alone would have held 55%"
  - "an offscreen coverage pass (max-blended coverage, composited at 55%): general, but it adds a render target; the owner deferred it to Afterglow, which needs one anyway"
  - "the window height from iced's draw viewport: a clipping container narrows it to its own bounds (iced_widget 0.14.2 container.rs), so the scope in its pane got a 1.8 px keyline instead of 4.5 px"
---

Desk delta 1 (docs/design/desk-deltas.md), owner's calls of 2026-12-19. Option `keyline` on the spectrum and on the oscilloscope, off by default (0.1).

- Under the spectrum line 5 px and under the scope trace 4.5 px, in a 1440-px-tall window, scaled by the window's height; crust (`halo::GROUND`) at 55%; drawn after the fill and before the line.
- `extend_keyline` (src/visuals/render/common.rs) works for any path running along x (either way): per pixel column the path's extremes, widened by a disc of half the width (round ends), one span per column, its top and bottom feathered over 1 px (the quads have no edge anti-aliasing). Each pixel is covered once, so 55% holds. CalmScope's body line and BandScope's segments are meant to reuse it. The trace's own per-segment density is left as 0.1 draws it.
- The window height reaches the visuals from the window's Opened and Resized events (src/ui/app/windowing.rs): a pop-out's visual from its window, every other visual from the main window; 1440 until the first event. Known gap: a visual docked back keeps the pop-out's height until the main window next resizes.

Measured on real captures (headless, 1720x1440, the owner's config, demo track 0:56-1:16 and Flower In A Hurricane 1:28-1:48), median WCAG contrast over a light:
- spectrum line, 2 px out on near-flat stretches: Halo 3.5-3.6:1 off, 4.9-5.0:1 on (worst 10% 2.9-3.0 to 3.9-4.0); lava 4.0-4.1 off, 5.4 on. The prototype claimed 3.5 to 7.5.
- scope trace against a 2-3 px ring around it: 2.9-3.0:1 off, 3.9-4.4:1 on (worst 10% 2.3-2.5 to 2.5-3.4). The prototype claimed 2.6 to 5.6.
The trace itself is unchanged: its extent per column (median 8 px, p90 25-30) and its brightest pixel (0.62-0.64) match off and on, and the kick's square waves and the clap's burst show in both.
