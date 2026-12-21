---
id: "01MAC2S42B6KMPJA0PX46EVKZY"
kind: "decision"
summary: "Takens: on a mono source StereoField draws the bass as (m(t), m(t - tau)); only exact mono (side < -50 dB) enters"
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
supersedes: "01MAC2AMSGMR6VWD9PXVQCAJAC"
rejected:
  - "embedding mid and treble too: opened, they become a dot cloud that reads as noise on video"
  - "deciding mono per band: mono bass inside a stereo mix is a real reading and should stay a line"
  - "an averaged, looser gate for lossy files: their mono parts overlap near-mono music, and -40/-25 still missed the test file from mid-song"
---

Desk delta 11 (2026-12-21), the owner's brief; this record restores its mono gate after a retune was tried and reverted the same day, and corrects that retune's record (01MAC2AMSGMR6VWD9PXVQCAJAC), whose claim that the averaged gate enters on the test file's mono part held only when the file was heard from 0 s. On a mono source (L = R) every StereoField point sits on the mid axis: one vertical line. Option takens (stereometer, shown with Field: Off / 1 ms / 2.5 ms; Off is 0.1). While the whole mix is mono, processor.rs feeds the bass band to the goniometer as the delay embedding (m(t), m(t - tau)) of its own mid signal instead of (L, R) (Packard et al. 1980; Takens 1981): a tone at f draws an ellipse width/height tan(pi f tau), a circle at tau = 1/(4f); tau = 0 reproduces 0.1 exactly. Mid and treble stay on the axis. Mono is judged on the full mix (MonoGate): side power under -50 dB re mid in every block for 2 s enters, above -40 dB leaves, digital silence holds; the embedding crossfades over 1 s. Only exact mono enters, on purpose: a mono video played from YouTube in the browser decodes to L = R and enters (the owner saw it); a downloaded Opus copy of a mono/stereo test did not, its mono part keeping side at -30 to -42 dB even averaged over a second, which overlaps the owner's most mono music (Victory Lap Five, -33 dB held 2 s). The retune (1 s average, -40 enter, -25 leave) entered on that file only from its start and never from mid-song (run through the processor itself), so the owner chose the brief's gate: a near-mono source stays a line rather than risk a false embedding on music. The correlators, rim and loudness keep the real L/R, so the rim stays ink; the faint L and R labels fade while embedded (state.rs). Tests: tau 0 equals 0.1's points; a 100 Hz tone at 2.5 ms gives side/mid 1 (within 5%) and at 1 ms 0.325; stereo never enters; a stereo track with a mono intro enters and leaves once. Cost: no measurable processing; same point count; H.264 at CRF 23 on a mono source +0.62 (1 ms) / +0.67 (2.5 ms) Mbit/s. Note for reading it: at 1 ms deep bass is narrow (tan(pi 50 Hz 1 ms) = 0.16), so 50 Hz mono bass draws a thin loop. tau to pick: 1 ms keeps every bass shape taller than wide; 2.5 ms is rounder but about 200 Hz (half a period) draws a flat (m, -m) line that can read as anti-phase.
