---
id: "01MA6YF4EEC7SJABPF120JQPE3"
kind: "convention"
summary: "one envelope family for everything that moves with the music: 40 ms attack, 300/300/400 ms releases"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/envelopes.rs"
  - "src/visuals/halo.rs"
---

Owner's direction, 2026-12-19 (desk mode: "one shared clock"): the backdrop, the wax, the mouth and anything later that pulses or breathes with the music read the same few envelopes with one attack/release family, instead of each part keeping its own constants. src/visuals/envelopes.rs holds it: `ATTACK_S` 0.04 s, `RELEASE_S` [0.3, 0.3, 0.4] s for bass, mid, treble (the backdrop's constants as they were, moved, not retuned), and `follow`, a one-pole step on an exact exponential, so it is frame-rate independent (two half steps land where one whole step does; tested). A new envelope takes these; a new constant goes here, named, not inline in a visual.
