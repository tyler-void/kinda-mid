---
id: "01MAC0EP0FHBKHXMXPVXWV1239"
kind: "decision"
summary: "Takens: on a mono source StereoField draws the bass as (m(t), m(t - tau)); option Off / 1 ms / 2.5 ms"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "src/visuals/stereometer/processor.rs"
  - "src/visuals/stereometer/state.rs"
  - "src/visuals.rs"
  - "src/visuals/registry.rs"
  - "src/persistence/visuals.rs"
  - "src/ui/settings/stereometer.rs"
  - "docs/design/desk-deltas.md"
spec: "docs/design/desk-deltas.md"
rejected:
  - "embedding mid and treble too: opened, they become a dot cloud that reads as noise on video"
  - "deciding mono per band: mono bass inside a stereo mix is a real reading and should stay a line"
---

Desk delta 11 (2026-12-21), the owner's brief. On a mono source (L = R) every StereoField point sits on the mid axis: one vertical line. Option takens (stereometer, shown with Field: Off / 1 ms / 2.5 ms; Off is 0.1). While the whole mix is mono, src/visuals/stereometer/processor.rs feeds the bass band to the goniometer as the delay embedding (m(t), m(t - tau)) of its own mid signal instead of (L, R) (Packard et al. 1980; Takens 1981): a tone at f draws an ellipse width/height tan(pi f tau), a circle at tau = 1/(4f); tau = 0 reproduces 0.1 exactly. Mid and treble stay on the axis. Mono is judged on the full mix (MonoGate): side power below -50 dB re mid for 2 s to enter, above -40 dB to leave, digital silence holds; the embedding crossfades over 1 s. The correlators, the rim and the loudness keep the real L/R, so the rim stays ink; the faint L and R labels fade out while embedded (state.rs). Tests: tau 0 equals 0.1's points; a 100 Hz tone at 2.5 ms gives side/mid 1 (within 5%) and at 1 ms 0.325; stereo never enters; a stereo track with a mono intro enters and leaves once. Captures (no mono track in the owner's library, the most mono at -24.5 dB side): Life Is Good downmixed to mono, and the same with 16 s of mono intro before its real stereo, media-src/proto/takens/ (three-way clips: the field alone, 1 ms, 2.5 ms). Cost: the processor runs the same (30 s of audio in 0.246% vs 0.233% of real time); the renderer draws the same number of points; H.264 at CRF 23 on the mono source +0.62 (1 ms) / +0.67 (2.5 ms) Mbit/s, PSNR at 3 Mbit/s away from the dome -0.11 / -0.08 dB. Tyler to pick tau: 1 ms keeps every bass shape taller than wide; 2.5 ms is rounder but about 200 Hz (half a period) draws a flat (m, -m) line that can read as anti-phase.
