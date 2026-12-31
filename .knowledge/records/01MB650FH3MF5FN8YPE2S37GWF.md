---
id: "01MB650FH3MF5FN8YPE2S37GWF"
kind: "decision"
summary: "on the open floor the loudness meter is a small readout in the bottom right corner, not bars"
provenance:
  origin: "contemporaneous"
  date: "2026-12-31"
paths:
  - "src/visuals/loudness/state.rs"
  - "src/ui/visuals.rs"
  - "docs/design/desk-deltas.md"
spec: "docs/design/desk-deltas.md"
rejected:
  - "a new option with its own measurement: the meter and its settings exist"
  - "the bars with their guide labels at the window's edge: an instrument panel, which the open floor avoids"
---

2026-12-31, the owner asked for a decibel indicator. The loudness meter already measures (EBU R 128, true peak), but the open floor had no place for it and fell back to stacked. Now, with that meter on, its content is drawn 150x56 px, 22 px from the corner: the right meter's level at 20 px, the left one's held peak at 11 px, a 2 px hairline from -40 to 0 dB with the peak as a tick; the peak turns the palette's danger red at its danger threshold (-1 dBTP). Numbers refresh every 0.2 s of audio so they can be read; the hairline moves every frame. Its own settings choose what is read; right-click opens them. Row, stacked and the bar keep the bars. The waveform and the spectrogram still have no place on the open floor.
