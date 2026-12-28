---
id: "01MAXR184ZW73XPG1MEHHKR7XY"
kind: "decision"
summary: "live beats: a clock predicts beats and bars from Live Zero's late picks; the lit backdrop swells on them, off by default"
provenance:
  origin: "contemporaneous"
  date: "2026-12-28"
paths:
  - "src/beats.rs"
  - "src/beats"
  - "src/visuals/halo.rs"
  - "src/meter.rs"
  - "src/persistence/schema.rs"
  - "src/ui/config.rs"
rejected:
  - "pulsing when a beat is reported: 100-200 ms late"
  - "the model's own downbeats for the bar: they wander, and two or three can fall in one bar"
  - "falling back to the CPU: about two cores all the time"
---

Stage B steps 2-4, 2026-12-28, by the owner's design rules. Audio is stamped with its capture time (AudioReader::position) and handed to a thread: resample to 22050 Hz, log-mel, live_zero_256.onnx on WebGPU every 8 frames, the published peak picking. Beats arrive up to about 200 ms late, so src/beats/clock.rs fits a line through the last 8 (weighted by confidence), needs 4 steady beats to start, restarts after 3 strays in a row, coasts 4 beats or 2.5 s, and votes on the bar (3 or 4 beats, votes halving every 16 beats) because the model's own downbeats wander: on Wii Theme from 1:00 the bar held every 4 beats throughout. While it runs, the backdrop's bass level becomes a swell peaking on each predicted beat (1 on the bar, 0.65 inside it, scaled by the bass's recent peak, 40 ms rise, 300 ms fall) and eases back to the bass when it stops. Settings main_window.beats (off) and beat_offset_ms (-200..500, 0), shown under a lit backdrop in builds with the feature. Measured on screen with the offset at 0: 94% swollen 33 ms after a hit, against the scope's 42 ms and 100 ms when following the bass. The model (9 MB, sha256 pinned) is downloaded into the data folder the first time it is turned on; a start-up self-check against CPU logits (0.05) turns beats off on a GPU that computes it wrongly. No repeated frames at 1720x1440, 60 Hz, on the RTX 3060 or the UHD alone; the UHD needs 150 ms of each 160 ms hop.
