---
id: "01MABT37XHBTTDNMBNSH4DD4F0"
kind: "decision"
summary: "Rosensweig: the treble as spikes rising from the lava's wax past a critical field; a third value of the sparks option"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "src/visuals/rosensweig.rs"
  - "src/visuals/halo.rs"
  - "src/visuals/render/shaders/halo.wgsl"
  - "src/persistence/schema.rs"
  - "src/ui/visuals.rs"
  - "src/ui/app/windowing.rs"
  - "docs/design/desk-deltas.md"
  - "README.md"
spec: "docs/design/desk-deltas.md"
rejected:
  - "spikes as a new object (instanced sprites on the wax's edge, like PannedSparks' sparks): the brief's point is a state of the wax itself, and a shader term costs nothing measurable"
  - "a lattice in arc length around each blob: as the bass swells a blob, its circumference changes and the spikes would slide and pop; columns laid out from the blob's centre keep them fixed to it"
---

Desk delta 10 (docs/design/desk-deltas.md), the owner's brief of 2026-12-21. Option value sparks: rosensweig (config page 'Treble'), lava backdrop only; on the Halo it falls back to glints; glints stays the default. src/visuals/rosensweig.rs gates the backdrop's treble envelope with hysteresis (on above 0.35, off below 0.22) and eases it with the envelope family's 40 ms attack and a 250 ms release, so spikes appear with a finite height but never inside one frame; halo.rs passes that field and PannedSparks' treble pan as uniforms (voices.z, voices.w; motion.w = 2). halo.wgsl's lava() also sums the metaball field's gradient and finds the heaviest blob under each pixel: spikes stand a fixed 3% of the window's height apart, laid out from that blob's centre (so they ride with it and a swelling blob grows more of them), only where the surface faces up (clamp(n.up)^0.6), leaning along n + 0.7 up, with profile ((1 + cos 2pi u) / 2)^k, k = 1 + 3.5 field, up to 1.5 spacings tall, x (1 + 0.5 pan side). A spike takes the rim's sheen (otherwise it read darker than the wax), and a rosewater band ~1.6 px along its outline brightens toward the tip (0.10 + 0.75 tip^1.5). Measured: no frame-time cost (lava pass at 1720x1440, full field: UHD 6.38 vs 6.39 ms, RTX 3060 0.654 vs 0.646 ms against glints). H.264, synthetic hats over a bed, extra at CRF 23: glints +2.99, soft +0.95, Rosensweig +0.83 Mbit/s; PSNR at 3 Mbit/s away from the expression -0.55 / -0.42 / -0.30 dB. Real capture (Victory Lap Five): 12.26 (glints) vs 9.90 Mbit/s at CRF 23. Clips and stills in media-src/proto/rosensweig/. Citation fixed in the spec: arXiv nlin/0604009 is Gollwitzer, Matthies, Richter, Rehberg and Tobiska; Richter and Barashenkov is nlin/0504009.
