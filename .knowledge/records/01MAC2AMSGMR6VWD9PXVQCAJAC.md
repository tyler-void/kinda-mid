---
id: "01MAC2AMSGMR6VWD9PXVQCAJAC"
kind: "decision"
summary: "Takens: on a mono source StereoField draws the bass as (m(t), m(t - tau)); mono = side averaged 1 s under -40 dB"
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
supersedes: "01MAC0EP0FHBKHXMXPVXWV1239"
rejected:
  - "embedding mid and treble too: opened, they become a dot cloud that reads as noise on video"
  - "deciding mono per band: mono bass inside a stereo mix is a real reading and should stay a line"
  - "the brief's -50/-40 dB with a count that restarts at every louder block: never enters on lossy (streamed) mono"
---

Desk delta 11 (2026-12-21), the owner's brief, with the mono gate retuned the same day. On a mono source (L = R) every StereoField point sits on the mid axis: one vertical line. Option takens (stereometer, shown with Field: Off / 1 ms / 2.5 ms; Off is 0.1). While the whole mix is mono, processor.rs feeds the bass band to the goniometer as the delay embedding (m(t), m(t - tau)) of its own mid signal instead of (L, R) (Packard et al. 1980; Takens 1981): a tone at f draws an ellipse width/height tan(pi f tau), a circle at tau = 1/(4f); tau = 0 reproduces 0.1 exactly. Mid and treble stay on the axis. Mono is judged on the full mix (MonoGate): the mix's mid and side power per sample averaged over 1 s; side under -40 dB re mid for 2 s enters, above -25 dB leaves, digital silence holds; the embedding crossfades over 1 s. The brief's -50/-40 with a per-block count never entered on streamed audio: on the owner's YouTube mono/stereo test (Opus) the mono part's side was -49 dB in the median 21 ms block but -30 dB or louder in one block in ten, so a run that restarts at any block above -50 never lasted 2 s (longest 1.2 s). Averaged over a second it sits at -30 to -44 dB, the stereo part at -5 to -14; of the owner's fifteen tracks the most mono 2 s held is -33 dB (Victory Lap Five), so the replayed gate enters on the test's mono part at 19 s, leaves 1 s into its stereo part, and enters on none of the music. The correlators, rim and loudness keep the real L/R, so the rim stays ink; the faint L and R labels fade while embedded (state.rs). Tests: tau 0 equals 0.1's points; a 100 Hz tone at 2.5 ms gives side/mid 1 (within 5%) and at 1 ms 0.325; lossy-style mono (side -55 dB with -32 dB bursts every 250 ms) enters and stays, and fails under the old gate; stereo never enters; a stereo track with a mono intro enters and leaves once. Cost: no measurable processing; same point count; H.264 at CRF 23 on a mono source +0.62 (1 ms) / +0.67 (2.5 ms) Mbit/s. tau to pick: 1 ms keeps every bass shape taller than wide; 2.5 ms is rounder but about 200 Hz (half a period) draws a flat (m, -m) line that can read as anti-phase.
