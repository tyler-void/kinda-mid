---
id: "01MAC2A66DZY5XFK38GV5B2EW9"
kind: "decision"
summary: "adaptive fall removed: no signal measure tells a beat from a wobble; the spectrum falls at the Fall slider's speed"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "src/visuals/spectrum/state.rs"
  - "src/persistence/visuals.rs"
  - "src/ui/settings/spectrum.rs"
supersedes: "01MABV86MKF4S1RCPY8TV49N45"
rejected:
  - "hold and spread the pulse state (no notches, but faster on beat-heavy music)"
  - "a gentler fast fall: still fires on any beat, since rate does not separate a beat from a wobble"
---

2026-12-21, the owner's choice after Empire State Of Mind. Adaptive fall (a band rising RISE_DB above its trough 1.5-3.5 times a second fell in 20 ms) made that hip-hop track fall too fast and its bass jagged. Measured on 30 s of it with the owner's settings (fft 8192, hop 512, rise 30 ms, fall 220 ms): bass toothiness (mean |2nd difference| between neighbouring points) 0.81 dB on, 0.38 off, 0.51 raw, so the eased line was more jagged than the measurement; jitter 0.91 vs 0.57 dB/frame. Cause: each band counted its own rises, so neighbours sat in different states (81 Hz over 3 dB under the set fall in 11% of frames, 93 Hz in 0.8%). A fix holding the pulsing (1 s release) and spreading it over 1/3 octave cut the teeth to 0.53 dB but raised jitter to 1.07 (patch kept outside the repo). It could not be tuned: the detector's rise rate in the bass was 2.0/s on Empire State and 2.1/s on Skrillex (2.8 breakcore, 1.0 River, 0.9 Tadow), and Empire State's raw bass swings hardest of six tracks (19.4 dB median per half second, Skrillex 13.8, breakcore 9.1). Wanting it calm there and moving on dubstep is taste, not signal. The commit is reverted; the Fall slider (smooth_fall, 220 ms) is the control: lower it by hand for fast music. A settings file with adaptive_fall left in it loads with an unsupported-key warning.
