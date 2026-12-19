---
id: "01MA7EYJ9Q95BZ7ZD2HFBJP39F"
kind: "decision"
summary: "StereoField: 0.1's dots coloured by band with a 60 ms trail, the half-disc's rim as the loudness and phase meter"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/stereometer/processor.rs"
  - "src/visuals/stereometer/render.rs"
  - "src/visuals/stereometer/state.rs"
  - "src/dsp.rs"
  - "src/persistence/visuals.rs"
  - "src/ui/settings/stereometer.rs"
rejected:
  - "new theme palette slots for the band colours: a recorded invariant says changing a palette's size changes what existing theme files decode to; the Mocha peach, pink and mauve are constants"
  - "a fading canvas buffer for the trail, as the prototype has: each dot's alpha by its age in samples (full through the 20 ms window, to 0 over the 60 ms before) is the same look without a render target"
---

Desk delta 7 (docs/design/desk-deltas.md), built by a delegated agent and reviewed 2026-12-19. Stereometer option `field`, off by default; it takes precedence over the mode and correlation-meter settings. Per-band dots from an LR4 split at 250 Hz / 4 kHz, every sample of the 20 ms window plus a 60 ms trail, each band scaled against its own peak over ~8 s (drawn at 0.8, gain capped at 8x), 55% alpha. The rim: width 1.2 + 7 x loudness (window RMS against its ~8 s peak, rise 30 ms, fall 300 ms), alpha 0.30 + 0.45 x loudness, colour from the palette's Corr Center toward Corr + / Corr - by the full-band correlation; no bar, no labels but L and R. No window-height scaling (the stereometer does not know it on main). Checked on headless captures: side-by-sides in media-src/proto/stereo-field/.
