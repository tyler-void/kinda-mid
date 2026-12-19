---
id: "01MA6ZTFCFJVQNXPZT7P1Q0BV8"
kind: "decision"
summary: "the analysis exports the 3-band oscilloscope lanes with band mode forced on, and the mouth's F1/F2"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/analysis.rs"
  - "src/visuals/halo.rs"
  - "examples/analyze.rs"
rejected:
  - "follow the settings folder's bands switch: with bands off there would be no lanes, and the brief's prototypes all need them"
  - "export only the mouth's springs (open, spread): the prototypes could not light the mouth from the mids' formants themselves"
---

From the desk-mode brief's export list, 2026-12-19. The oscilloscope runs through its own processor with the settings folder's configuration but `bands` forced on, so every prototype has the three lanes (bass and mid waveforms, treble an envelope of slice maxima) with the automatic gains already applied, as drawn; each lane is resampled to 1024 points. The halo's `Frame` now carries the F1 (300-1000 Hz) and F2 (1-3 kHz) levels its mouth follows. examples/analyze.rs refuses an output stem whose .f32 is its input (a re-run once overwrote the audio with records).
