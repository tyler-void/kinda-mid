---
id: "01MA4JMX1KB7ZYHH2RFTSXXW4Z"
kind: "gotcha"
summary: "the frame clock goes quiet in silence, so anything animated without audio must hold it awake"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "src/ui/widgets/frame_clock.rs"
  - "src/meter.rs"
---

`MeterEngine::advance` reports quiescence once the visuals are quiet and the captured samples are all zero, and `FrameCoordinator` then stops requesting frames until audio returns. That saves power for meters, but an animation drawn without audio (the backdrop) freezes, and only events such as focus changes force a few frames: it "moves a bit and stops".

`FrameCoordinator::set_ambient(true)` disables quiescence; the app sets it whenever a lit backdrop is on.
