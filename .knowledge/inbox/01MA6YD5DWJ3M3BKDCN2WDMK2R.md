---
id: "01MA6YD5DWJ3M3BKDCN2WDMK2R"
kind: "decision"
summary: "the halo runs on dt: the drift clock takes every dt in full, envelopes and springs at most 0.25 s"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/halo.rs"
rejected:
  - "clamping one dt for everything: after every stall (hidden window, suspend) the drift would land somewhere other than wall time, so the backdrop would not behave as before"
  - "keeping Instants inside advance: it could not run on a synthetic clock, so offline analysis and tests would need sleeps or fake clocks"
---

Owner's rule, 2026-12-19, for running the backdrop offline. `HaloState::advance` takes dt (s) instead of an Instant. The drift clock (`time`, what the shader's light paths and blobs move on) adds every dt unclamped, so after a stall it is where wall time says, as before. The envelopes and springs take dt clamped to 0.25 s, so the first frame after a stall is one long step, not a jump (as before: the old code clamped there). The live widget gets dt from `tick(now)`, wall-clock seconds since the last frame drawn (0 for the first).

One difference from before, deliberate: the drift clock used to start when the state was created and now starts at the first frame drawn, so it is shifted by the few milliseconds between the two. Test: `the_drift_clock_keeps_wall_time_while_envelopes_take_capped_steps`.
