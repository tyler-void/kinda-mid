---
id: "01MA7EYJ591CKAJECQGFRJGKZ2"
kind: "decision"
summary: "Afterglow: the spectrum line's last seconds rise into the sky; built on a reusable offscreen target"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/spectrum/afterglow.rs"
  - "src/visuals/render/offscreen.rs"
  - "src/visuals/render/shaders/afterglow.wgsl"
  - "src/visuals/render/shaders/coverage.wgsl"
  - "src/visuals/spectrum/render.rs"
  - "src/visuals/spectrum/state.rs"
rejected:
  - "an 8-bit exposure buffer: the 2.6 s fade rounds to no change per frame and the glow never clears; Rgba16Float"
  - "depositing the line wherever it is: a line resting on the floor in silence breathes a pink haze into the sky, against 'silence clears the sky'; the deposit is gated off at the floor"
---

Desk delta 6 (docs/design/desk-deltas.md), built by a delegated agent and reviewed 2026-12-19. Spectrum option `afterglow`, off by default. With it on the spectrum takes iced_wgpu's Primitive::render path: a coverage pass writes the line, an advect pass moves the 1/3-resolution Rgba16Float exposure buffer up 82 px/s (1440-px units, by the spectrum's bounds height), sways it 0.3 px at 1.7 Hz, fades it with 2.6 s, then it is composited with screen at 90% under the fill and line, fading out over the 140 px above the floor. src/visuals/render/offscreen.rs holds the reusable pieces: RenderTarget, PingPong, and a max-blended CoveragePass (the infrastructure the keyline's coverage pass was deferred to). Frames keep coming for 13 s after the line leaves the floor so the glow can fade. The sway follows the spec's numbers, not the prototype's (which drifted about 15 times more, more slowly). Checked on headless captures (owner's config): side-by-sides in media-src/proto/afterglow/.
