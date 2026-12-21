---
id: "01MABYY9DNRA56DNYT1FD08DK0"
kind: "decision"
summary: "Lacquer: the treble sets how glossy the lava's wax is, per section, matte (0.1) to a tight key-light highlight"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "src/visuals/lacquer.rs"
  - "src/visuals/halo.rs"
  - "src/visuals/render/shaders/halo.wgsl"
  - "src/persistence/schema.rs"
  - "src/ui/app/windowing.rs"
  - "docs/design/desk-deltas.md"
  - "README.md"
spec: "docs/design/desk-deltas.md"
supersedes: "01MABWJ8KR31KB30K4GCXT6Y82"
rejected:
  - "spikes on the lava's wax: two motions on one object, tiring to watch"
  - "a ferrofluid pool on the open floor: dark ink did not blend with the lit room"
  - "Chladni figures in the pool's place: too abstract to read"
---

Desk delta 10, third rework (2026-12-21), after Tyler's verdicts: spikes on the wax tired the eye (two motions on one object); the ink pool did not blend (dark ink looked dead next to the lit wax and lights); Chladni figures were too abstract to read (a sigil). Now sơn mài: option value sparks: lacquer (config page 'Treble'), lava only, glints on the Halo; any layout. src/visuals/lacquer.rs: the gloss eases (about 1 s both ways) toward the treble envelope's held peak (let go over 0.6 s); matte below a held 0.2, full lacquer above 0.7; hats on eighth notes move it by under 0.05. halo.wgsl's lava(): the wax as a height sqrt(field - SURFACE + 0.02), its slope from a smoother copy of the field (sum of q^3, whose gradient fades to zero at each blob's reach; the drawn sum of q^2 creased the highlight at blob joins); relief 28% of the shorter side; one fixed key light from the top left, invented for looks, so the highlight moves only as the wax moves; Blinn exponent 6 (satin) to 160 (lacquer) with gloss squared, strength with gloss, plus a clear-coat Fresnel (1 - n.v)^5 x 0.12; the mix toward rosewater capped at 55%, never white. With lacquer on, the treble's rim sheen is off (the rim keeps 0.1's 0.12) so the two do not stack. Measured: no frame-time cost (lava pass at 1720x1440, full gloss: UHD 6.18 vs 6.13 ms, RTX 3060 0.627 vs 0.620 against glints); H.264, synthetic hats over a bed, extra at CRF 23 +0.71 Mbit/s (glints +2.99, soft +0.95), PSNR at 3 Mbit/s away from the expression -0.33 dB; real capture (Victory Lap Five at 60 s) 9.60 Mbit/s against glints' 12.26. Noted for tuning: where two merged blobs form a long ridge the highlight becomes a bright streak at the cap. Captures in media-src/proto/rosensweig/ (*-lacquer-side-by-side.mp4, *-lacquer-stills.png). The Rosensweig and Chladni code is gone from the branch.
