---
id: "01MA7JAVT0AP9HRQ2YAJWAG77Q"
kind: "decision"
summary: "the open floor's mouth is centred over the stereometer's dome, 40% wide; amends the Layout record's 56%"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/halo.rs"
  - "docs/design/desk-deltas.md"
spec: "docs/design/desk-deltas.md"
rejected:
  - "centring at 56% of the width under 300 Hz-3 kHz on the spectrum's axis, as first specced: on screen it sat about 100 px right of the dome and read as off centre"
  - "moving the stereometer to 56% under the mouth: it is centred because stereo is symmetric and a mono signal should rise up the middle"
---

The open floor's mouth (halo.wgsl's placement uniform, set in src/visuals/halo.rs) is centred at 50% of the width, 40% wide, rows 24%-74%: over the stereometer's dome and the scope's middle. This amends one line of the Layout record (01MA7C0M1XHK2AMWXVAY2VT3KR), which centred it at 56% so it sat under 300 Hz-3 kHz; the rest of that record stands.

Why: Tyler saw the lips off centre. At 56% the mouth sat about 6% of the width (about 100 px at 1720) right of the dome's axis. Where the mouth sits is only visual: it always speaks the mids (250 Hz-4 kHz) whatever its position, so lining it up with the spectrum's mid frequencies bought little. Centred, it lies under roughly 160 Hz-2.5 kHz of the spectrum's axis.
