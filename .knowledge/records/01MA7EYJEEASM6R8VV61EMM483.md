---
id: "01MA7EYJEEASM6R8VV61EMM483"
kind: "decision"
summary: "MelodyThread: the melody's pitch drips off the spectrum line; the pitch from the mix sits behind one function"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/dsp.rs"
  - "src/visuals/spectrum/render.rs"
  - "src/visuals/spectrum/state.rs"
  - "src/persistence/visuals.rs"
  - "src/ui/settings/spectrum.rs"
rejected:
  - "a piano roll or note lanes: a dashboard"
---

Desk delta 9 (docs/design/desk-deltas.md), built by a delegated agent and reviewed 2026-12-19. Spectrum option `melody_thread`, off by default. The owner's rule: the pitch comes from the mix for now, behind one function, SpectrumState::melody_pitch (today dsp::MixPitch::track: the prototype's harmonic sum over MIDI 45-81, confidence > 2.2 x the mean and a voice-band level > 0.18), so an isolated vocal (YIN or pYIN, per the spec) replaces it later. A bead on the line at the pitch; each snapshot leaves a point that falls 74 px/s (by the spectrum's bounds height), width 0.9-4.3 px by loudness, fading over 3.4 s; a gap over 0.1 s breaks the thread. Measured on a headless capture of Flower In A Hurricane: the mix pitch jumps between candidates frame to frame, so the thread scribbles sideways near 200-300 Hz instead of dripping; it needs the isolated vocal before it reads as a melody. Side-by-sides in media-src/proto/melody-thread/.
