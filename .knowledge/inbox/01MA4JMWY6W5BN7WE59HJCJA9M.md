---
id: "01MA4JMWY6W5BN7WE59HJCJA9M"
kind: "decision"
summary: "backdrop: one layer per band (bass pulses lights or lava wax, mids speak as a ridgeline mouth, treble lights surfaces)"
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
  - "src/meter.rs"
supersedes: "01MA4FC4DNZXZDGV3RVSNCD6JQ"
rejected:
  - "drawing with iced canvas gradients: CPU tessellation every frame for a full-window effect"
  - "a separate audio analysis: the spectrum already computes the bins; reusing them costs a few sums"
  - "animated (per-frame) grain: crawling noise distracts from the meters"
  - "contour lines of a heat field driven by mids and treble (the daily-drip wall lines): the music changed the field's speed and shape directly, so they jumped"
  - "soft aurora ribbons for the mids: the owner wanted something stringy and ordered that springs back"
  - "eight strings, each a mini spectrum of its slice of the mids: lively, but the owner wanted a shape that speaks"
  - "rising coloured motes for the treble: objects pull the eye away from the meters"
  - "the bass level alone: a sustained 808 holds it nearly flat, so the wax stayed swollen"
  - "levels on the display's auto range: its top comes from summed bands elsewhere, which squeezed the bass into the bottom third"
---

`main_window.backdrop` is `plain`, `halo` or `lava`. A lit backdrop is one full-window quad (`HaloParams`, uniform `Uniforms` = WGSL `Halo`; a test checks the size, another validates the shader with naga) on Mocha crust `#11111b` under fixed grain. The visuals draw no backgrounds, so they sit on it; the bar never gets it.

**The rule that makes it feel calm:** every layer moves on its own clock, and the music only changes how big, bright, bent or open it is, through smoothed envelopes or springs. Never let the music scale a layer's time or reshape a noise field directly: the first version did (mids scaled the plumes' speed as `time * speed`), and the whole field jumped.

**Measuring each band** (`SpectrumState::voices`, `mid_detail`): every band has its own automatic gain (`VoiceGain`: a 2 s running average and a peak that relaxes over 1.5 s; 0 sits 3 dB under the average), so it swings fully whatever the mix's loudness. The display's auto range is the wrong yardstick: its top comes from summed bands elsewhere, and on 2026-12-18 it held the bass between 0.2 and 0.5.

- **Bass** (30-120 Hz) = 0.45 x its level + 0.8 x its attacks (`BassAttack`: spectral flux over the bass bins on its own gain). The long FFT window smears each hit of a sustained 808 to under 1 dB, so level alone kept the wax swollen; with attacks, a DNA-style section pulsed about 31 times in 23 s instead of 3. Envelope: 40 ms attack, 300 ms release. `halo` draws daily-drip's five drifting lights (`web/app.js` HALO/ALPHA, at 0.42 brightness), swelling +22%; `lava` draws seven metaballs rising and sinking like wax, field (1-d²/R²)², surface at 0.5, half the opacity of a light's centre, swelling +55% so they merge on the beat.
- **Mids** (250 Hz-4 kHz) speak: a mouth drawn in 44 ridgelines (each row hides the ones behind it; the shader checks only the rows that can reach a pixel, front to back with a running horizon, so it stays cheap on an integrated GPU). The first formant's energy (300 Hz-1 kHz) opens the jaw; the second (1-3 kHz) against the first spreads the lips for "ee" or rounds them for "oo". Jaw and lips are damped springs (5.5 Hz, damping ratio 0.45). The 128-point mid detail rides on springs too (3-5 Hz, ratio 0.3, plucked when a point rises) and ripples along every row, most on the lips.
- **Treble** (4-16 kHz) only lights surfaces: up to 1.5% of the grain's specks glint for a moment, and the wax's rim gets a sheen. No objects, so nothing pulls the eye.

While a lit backdrop is shown, the frame clock does not go quiet in silence (`FrameCoordinator::set_ambient`), so it keeps drifting between songs.
