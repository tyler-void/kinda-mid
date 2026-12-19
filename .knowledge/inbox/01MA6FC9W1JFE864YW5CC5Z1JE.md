---
id: "01MA6FC9W1JFE864YW5CC5Z1JE"
kind: "gotcha"
summary: "a faded fill segment needs a fade weight at each end: one weight at its midpoint drew hard-edged blocks"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/render/common.rs"
  - "src/visuals/render/shaders/sdf.wgsl"
---

Seen 2026-12-19 in the oscilloscope's dissolving ends: where the trace is flat and sparsely sampled, a single fill segment spans much of the fade zone, and `extend_filled_line_faded` gave it one alpha (its midpoint's), so the fade showed as steps with hard vertical edges. `baseline_segment_instance` now takes `[weight0, weight1]`. With `fade` (colours run from the trace to the baseline, so they cannot carry the ends' weights) the weights travel in `params`: y = 1 + weight1 (still > 0.5, the fade flag), z = weight0, and `sdf.wgsl` scales the alpha by `mix(z, y - 1, endpoint)` before premultiplying. Without `fade` the weights scale each end's colour. Callers that do not fade pass [1, 1].
