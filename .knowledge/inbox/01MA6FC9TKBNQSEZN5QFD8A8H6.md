---
id: "01MA6FC9TKBNQSEZN5QFD8A8H6"
kind: "decision"
summary: "the film grain is a screen-space overlay drawn last, over every layer; treble glints show only on lit surfaces"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/render/shaders/grain.wgsl"
  - "src/visuals/render/shaders/halo.wgsl"
  - "src/visuals/halo.rs"
  - "src/ui/visuals.rs"
rejected:
  - "grain inside the backdrop shader (as before): the curves, labels and meters sat on top of it, so the grain read as part of the background rather than of the picture"
  - "glints anywhere on the ground: nine reseeds a second over the whole window, which flickered on bare crust and cost encoders a spike every ~7th frame"
---

Owner's call, 2026-12-19, after a design review. `grain()` is the last layer of the main window's `stack!` (`ui/visuals.rs`), its own primitive (`GrainParams`, `grain.wgsl`): the same pixel-locked hash and strength (`GRAIN` 0.05) as before, now as premultiplied white specks over everything, as grain on a print. It only draws: iced 0.14's `Stack` hides the cursor from lower layers only when a layer's `mouse_interaction` is not `None`, so hover readouts still reach the visuals.

The backdrop keeps only the treble's glints, masked by `surface` (a private var set by `lava` to the wax body, or by `lights` to their glow), so they glint on the wax and never on the bare ground.

Same review: `WAX` 0.5 -> 0.38, so the wax is a quieter ground with crust between blobs. The mouth keeps its position (rejected moving it into the strip above the curve: under auto range the top is the loudest band + 3 dB, so that strip is not empty) and is restyled to read as texture under the spectrum's crisp line: a Gaussian stroke (`STROKE` 0.0009 of the height, about 1.3 px at 1440), lavender (`contours[1]`) on the lips instead of warm peach-pink, lower alpha (lips 0.3 -> 0.16, ridges 0.07 -> 0.045).
