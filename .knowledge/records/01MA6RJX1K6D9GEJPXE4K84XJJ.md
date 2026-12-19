---
id: "01MA6RJX1K6D9GEJPXE4K84XJJ"
kind: "decision"
summary: "oscilloscope 3-band mode: LR4 crossovers, bass and mid waves on own triggers, a treble envelope, per-band auto gain"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/oscilloscope/"
  - "src/persistence/visuals.rs"
  - "src/ui/settings/oscilloscope.rs"
  - "src/visuals.rs"
rejected:
  - "one trigger and one window for all three bands: a 15 ms mid window shows a fraction of a bass cycle, and an 80 ms bass window turns the mids into a smear"
  - "the treble as a raw trace: at 4-16 kHz a waveform is a solid band at any window that shows the beat; its envelope shows the hats and transients"
  - "growing the oscilloscope palette to three colours: changing a palette's size changes what existing theme files decode to (invariant 01MA4CK5G4FCA7STT37TG00K4A)"
---

Owner's brief, 2026-12-19. Off by default (`bands: false`), so OpenMeters' oscilloscope is unchanged.

**Split** (`bands::Crossover`): channel 1 through Linkwitz-Riley 4th-order crossovers (two Butterworth RBJ biquads each, f64), defaults 200 Hz and 4 kHz (`crossover_low`/`crossover_high`, kept inside 20 Hz..0.45 fs and at least 1.5x apart). LR4 low-pass + high-pass at one frequency is a 2nd-order all-pass, so the bass also passes the upper crossover's all-pass: the three bands sum to AP(f1)AP(f2), flat in magnitude. Measured 0.00000 dB worst error 20 Hz-20 kHz (test `the_three_bands_sum_flat_in_magnitude`, 0.1 dB allowed).

**Lanes**: bass and mid are waveforms, each on its own `StableTrigger` running on that band, with its own window (`bass_window` 80 ms, `mid_window` 15 ms). The window is the whole number of locked periods nearest the configured duration, so a periodic band stands still; unlocked, it falls back to exactly the duration. `BandProcessor::window_cycles` is the one place a later beat-locked mode (one beat or bar from the detected beat) would replace. Treble is a full-wave envelope (one pole, attack 3 ms, release 40 ms, as time constants: test `the_envelope_rises_in_3_ms_and_falls_in_40_ms`), reduced to 1 kHz (max per slice) and scrolled over 1.5 s.

**Auto gain** (`BandGain`, `band_gain` on by default in the mode): a peak follower, instant up, 1.5 s release, toward 0.8 of full scale, gain clamped 0.25x..16x (+24 dB) so -60 dBFS noise reaches at most -36 dBFS. Each lane is labelled with its band and the gain applied (`bass x1.3`), since the oscilloscope has no amplitude axis to keep honest otherwise.

**Phosphor** (`phosphor`, 100 ms, 0 = off): up to 8 earlier bass and mid traces drawn under the current one with alpha 0.55 e^(-age/phosphor), aged by audio time and cleared on a new epoch. Not on the treble: an afterglow of a scrolling envelope means nothing.

**Layouts** (`band_layout`): stacked lanes (treble top, bass bottom) or overlaid translucent (alpha 0.75) traces. Colours from the theme's two oscilloscope colours: bass the first, treble the second, mid their blend.

Render params became a list of traces (`Trace { samples, color, kind: Wave | Envelope }`) so ghosts, waves and envelopes share one primitive; classic mode builds the same traces as before.
