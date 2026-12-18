---
id: "01MA4CK5F9Q54Q83NZ4ANANZS5"
kind: "gotcha"
summary: "line decimation keeps each pixel column's min and max, so dense high-frequency bins draw as a jagged band"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "src/visuals/render/common.rs"
  - "src/visuals/spectrum/render.rs"
symbols:
  - "src/visuals/render/common.rs#decimate_line"
---

`line_point_budget` allows two points per pixel column and `decimate_line` keeps each column's extrema. On a logarithmic axis the upper octaves pack many FFT bins into one column, so the line zigzags between the column's lowest and highest bin: above ~1-2 kHz the spectrum reads as a thick, noisy band.

Settings only narrow it: a smaller `fft_size` (fewer bins per column) and longer exponential averaging (less variance between bins). On 2026-12-18 FFT 4096 with 0.8 s averaging still looked grassy from 3 to 10 kHz. A smooth, Easy Effects-like curve needs a different reduction (averaging into fewer log-spaced points), not a setting.
