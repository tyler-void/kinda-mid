---
id: "01MABWJ8KR31KB30K4GCXT6Y82"
kind: "decision"
summary: "Rosensweig moved off the wax: a still ferrofluid pool on the open floor whose fixed spikes rise with sections"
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
supersedes: "01MABT37XHBTTDNMBNSH4DD4F0"
rejected:
  - "spikes on the lava's wax (the first version): two motions on one object, tiring to watch"
  - "the backdrop's envelope family (40 ms attack): the spikes followed each hat; a still place needs them to change with sections"
---

Rework of desk delta 10 (2026-12-21). Tyler's verdict on the first captures, spikes on the lava's wax: fun to look at but tiring to the eyes ('nhin vui nhung moi mat'); the wax already moves with the bass, so the eye followed two motions on one object, and the treble needs a still place of its own. Now: on the open floor (either lit backdrop; glints on other layouts), halo.wgsl's pool() draws a low ink band along the bottom edge (3.5% of the height plus the back row's feet) that the stereometer's dome parts (tapering over ~50 px of 1440 beside it) and that tapers out over 5% of the width at the window edges. Two staggered rows of spikes, a hex lattice at a low angle: front crests at whole spacings (3% of the height, fixed px), back row half a spacing over, 0.3 spacings higher, 60% as tall, darker. Only height and sharpness change ((1 + cos 2 pi u) / 2)^k, k = 1 + 3.5 field, up to 3 spacings; tips reach ~1260 of 1440, under the scope's lane (1190). x (1 + 0.5 pan side). Material: ink, a lavender sheen on the left flank only, no fill colour, no outline. src/visuals/rosensweig.rs: the hysteresis gate (on above 0.35, off below 0.22) and, on purpose slower than the backdrop's envelope family (01MA6YF4EEC7SJABPF120JQPE3), a held section peak (let go over 0.6 s) eased over 0.3 s up and 0.6 s down, so hats on eighth notes move the height by under 0.12 of its range. The wax is back to 0.1's (halo.wgsl's lava() equals main's). The pool is skipped above its highest possible tip: no measurable frame-time cost (lava pass at 1720x1440, full field: UHD 5.88 vs 5.81 ms, RTX 3060 0.536 vs 0.528; without the skip the UHD paid +0.57 ms). H.264, synthetic hats over a bed, extra at CRF 23: pool +0.71 Mbit/s (glints +2.99, soft +0.95, on the wax +0.83); PSNR at 3 Mbit/s away from the expression -0.35 dB. Real capture (Victory Lap Five at 60 s): 9.49 Mbit/s at CRF 23 (glints 12.26, on the wax 9.90). Tests: the gate, sections not hats, the fixed lattice, tips under the scope at three window heights, the dome's parting and the edges' taper, the sharpening, the shader's constants. Captures: media-src/proto/rosensweig/ (three-way clips and stills: 0.1, on the wax, the pool).
