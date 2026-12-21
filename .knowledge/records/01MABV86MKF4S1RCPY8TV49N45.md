---
id: "01MABV86MKF4S1RCPY8TV49N45"
kind: "decision"
summary: "adaptive fall: a band that keeps rising sharply falls in 20 ms, a steady one keeps smooth_fall; off by default"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "src/visuals/spectrum/state.rs"
  - "src/persistence/visuals.rs"
  - "src/ui/settings/spectrum.rs"
rejected:
  - "a faster fall for every band (80 ms): shows more on energetic music but makes calm music flicker 45-55% more, which is why 220 ms was chosen"
  - "a shorter FFT: the owner's simulation shows FFT size matters only from 1/16 notes up; the fall is what hides a 1/8-note wobble"
---

The owner's request (2026-12-21): the smooth spectrum moves too slowly for dubstep. Their simulation (110 Hz, 24 dB wobble at 140 BPM, through BandEase) showed the 220 ms fall is the main cause, not the FFT size: at a 1/8-note wobble the line keeps 2.2 of 24 dB. Measured with examples/analyze on real excerpts (raw = rise and fall 0), swing kept per region with fall 220 ms: Skrillex 'First Of The Year' drop 34-44%, Wii Theme 41-48%, a breakcore track 35-45%; a uniform 80 ms fall keeps 54-78% but adds 45-55% frame-to-frame jitter on calm music (River Flows In You 0.33 -> 0.48 dB a frame, FKJ & Masego 'Tadow' 0.73 -> 1.14). Option adaptive_fall (spectrum, smooth mode, 'Adaptive fall'), off by default: per band (BandEase's Rhythm) a rise counts when the level climbs 3 dB above its trough (the trough follows down at once, drifts up 12 dB/s), once until it falls back within 1.5 dB; rises are counted with a 1 s leak; between 1.5 and 3.5 rises a second the fall eases from smooth_fall to 20 ms (short enough for a 140 BPM eighth-note swing to fall ~23 of 24 dB). Thresholds tuned on the raw bands: 34-36% of band-time counts as pulsing on the three energetic excerpts, 5-7% on the calm ones. Result: breakcore sub 38 -> 77%, bass 35 -> 55%; Wii sub 48 -> 67%, air 45 -> 73%; Skrillex sub 34 -> 47%, low-mid 39 -> 54%; calm music's jitter +8-9% (River 0.33 -> 0.36, Tadow 0.73 -> 0.79). Tests: a 24 dB wobble shows > 18 dB with it (< 6 without); a steady band with calm music's noise (+-1.3 dB) eases exactly as without.
