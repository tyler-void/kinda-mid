---
id: "01MA74AM29NT3XSMY0JC5BEF6E"
kind: "decision"
summary: "the analysis also exports the single scope trace as the settings draw it, persistence included"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/analysis.rs"
rejected:
  - "only the 3-band lanes: the owner runs the v0.1 single trace (bands off), and judges kinda-mid on it; the lanes are a different visual"
---

Owner's direction, 2026-12-19: keep the v0.1 design and measure it on whole songs. A second oscilloscope processor runs with the settings folder's configuration and bands forced off; the record's `scope` field is its first channel resampled to 1024 points and blended by `persistence_time_constant` exactly as src/visuals/oscilloscope/state.rs blends it (no blend at 0, the owner's value). This is what the music-sections skill measures as the scope's jitter, busyness and carrier.
