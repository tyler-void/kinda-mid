---
id: "01MA4FC4DNZXZDGV3RVSNCD6JQ"
kind: "decision"
summary: "Halo backdrop: daily-drip's five drifting lights and grain as one wgpu quad, swelling with the spectrum's bass"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "src/visuals/halo.rs"
  - "src/visuals/render/shaders/halo.wgsl"
  - "src/visuals/spectrum/state.rs"
  - "src/ui/visuals.rs"
  - "src/persistence/schema.rs"
rejected:
  - "drawing the lights with iced canvas gradients: CPU tessellation every frame for a full-window effect"
  - "a separate audio analysis for the pulse: the spectrum already computes the bins; reusing them costs one sum"
  - "animated (per-frame) grain: crawling noise distracts from the meters; daily-drip's grain is fixed too"
---

`main_window.backdrop = halo` draws `HaloParams` under the visuals: one triangle-strip quad, a 128-byte uniform, no vertex buffer. The shader (`halo.wgsl`) copies the owner's daily-drip Halo (`web/app.js` HALO and ALPHA tables: Mocha peach, pink, their bridge, mauve and a small teal spark, each drifting back and forth along its own path with its own period) on Mocha crust `#11111b`, with pixel-locked white grain.

Deliberate differences from the web page: brightness is 0.42 of the page's, because curves must stay readable over it; and the lights grow (+22% radius) and brighten (+55%) with the bass. The bass is `SpectrumState::bass`: mean power of the 30-120 Hz bins on the displayed level scale, squared so only strong bass registers, followed by an envelope with 40 ms attack and 450 ms release (`HaloState`). With no spectrum shown, the lights just drift.

The visuals draw no backgrounds of their own, so they sit directly on the Halo. The bar never gets the backdrop. Keep `Uniforms` and the WGSL `Halo` struct in step; a test checks the size and another validates the shader with naga.
