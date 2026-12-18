---
id: "01MA4JMWY6W5BN7WE59HJCJA9M"
kind: "decision"
summary: "backdrop: one layer per band (bass swells lights or lava wax, mids play string spectra, treble lights motes)"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "src/visuals/halo.rs"
  - "src/visuals/render/shaders/halo.wgsl"
  - "src/visuals/spectrum/state.rs"
  - "src/ui/visuals.rs"
  - "src/persistence/schema.rs"
  - "src/ui/widgets/frame_clock.rs"
supersedes: "01MA4FC4DNZXZDGV3RVSNCD6JQ"
rejected:
  - "drawing with iced canvas gradients: CPU tessellation every frame for a full-window effect"
  - "a separate audio analysis: the spectrum already computes the bins; reusing them costs a few sums"
  - "animated (per-frame) grain: crawling noise distracts from the meters"
  - "contour lines of a heat field driven by mids and treble (the daily-drip wall lines): the music changed the field's speed and shape directly, so they jumped"
  - "soft aurora ribbons for the mids: the owner wanted something stringy and ordered that springs back"
---

`main_window.backdrop` is `plain`, `halo` or `lava`. A lit backdrop is one full-window quad (`HaloParams`, uniform `Uniforms` = WGSL `Halo`; a test checks the size, another validates the shader with naga) on Mocha crust `#11111b` under fixed grain. The visuals draw no backgrounds, so they sit on it; the bar never gets it.

**The rule that makes it feel calm:** every layer moves on its own clock, and the music only changes how big, bright or bent it is, through smoothed envelopes or springs. Never let the music scale a layer's time or reshape a noise field directly: the first version did (mids scaled the plumes' speed as `time * speed`), and the whole field jumped.

- **Bass** (30-120 Hz, level^1.5, 40 ms attack / 450 ms release): `halo` draws daily-drip's five drifting lights (`web/app.js` HALO/ALPHA, at 0.42 brightness), swelling +22%; `lava` draws seven metaballs rising and sinking like wax, field (1-d²/R²)², surface at 0.5, half the opacity of a light's centre, swelling +55% so they merge on the beat.
- **Mids** (250 Hz-4 kHz): eight hairline strings, each a 16-point spectrum of its own slice of the mids (`SpectrumState::mid_detail`, 128 log-spaced points; low mids on the bottom string). Every point is a damped spring (3-5 Hz, damping ratio 0.3) on the CPU, plucked when its level rises, so it leaps, overshoots and springs back; the ends are pinned.
- **Treble** (4-16 kHz): two depths of motes rising at a steady pace, each in a house colour; more fade in, and they twinkle, as the treble rises.

While a lit backdrop is shown, the frame clock does not go quiet in silence (`FrameCoordinator::set_ambient`), so it keeps drifting between songs.
