---
id: "01MB650S61EQ1GPZF93WR1N7ZQ"
kind: "decision"
summary: "PannedSparks is removed with 0.1's glints; nothing on the backdrop sparkles any more"
provenance:
  origin: "contemporaneous"
  date: "2026-12-31"
paths:
  - "src/visuals/halo.rs"
  - "src/visuals/render/shaders/halo.wgsl"
  - "docs/design/desk-deltas.md"
spec: "docs/design/desk-deltas.md"
supersedes: "01MA7C1ANJYGTQFW6DBB0H9V4V"
rejected:
  - "keeping soft sparks and dropping only the glints: the owner's own setting was soft, and those are what bothered them"
---

2026-12-31, the owner asked for the sparkles to be removed outright. src/visuals/sparks.rs, sparks.wgsl and the sparks option are deleted; the last version with them is 0.3.0. What was measured stays useful for any later small bright detail: 1-px glints re-drawn 9 times a second cost 3.5 dB PSNR on the wax and grain at 3 Mbit/s and 2.08 Mbit/s at CRF 23, soft 0.25 s discs 0.4 dB and 0.30 Mbit/s.
