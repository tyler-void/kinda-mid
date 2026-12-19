---
id: "01MA7C1AXNBAG4KFXP4T1CDXP6"
kind: "decision"
summary: "CalmScope and BandScope as one oscilloscope option, style: Classic (0.1), Calm or Segments"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/oscilloscope/styles.rs"
  - "src/visuals/oscilloscope/processor.rs"
  - "src/visuals/oscilloscope/render.rs"
  - "src/visuals/oscilloscope/state.rs"
  - "src/persistence/visuals.rs"
  - "src/ui/settings/oscilloscope.rs"
rejected:
  - "two options (calm: bool and band_layout: segments) as the spec names them: the two deltas exclude each other, so the owner asked for one option with three values on the oscilloscope"
  - "zero-phase one-pole band splits for Segments, as the prototype has: the spec's pointer says bands.rs already splits, so its Linkwitz-Riley crossover does, at the spec's edges (250 Hz, 4 kHz)"
---

Desk deltas 4 and 5 (docs/design/desk-deltas.md); the owner's call: one option, three values, on the oscilloscope. 3-band mode, when on, takes precedence.

- Calm (oscilloscope/styles.rs Calm, run in the processor on channel 1's captured window): the zero-phase low-pass near 1.1 kHz, held per sample (rise 15 ms, fall 90 ms), drawn 1.7 px at 95% with a 13% fill; 0.1's trace as a ghost at 16%, lifted to 78% by a hit (energy above 1.1 kHz in the newest 45% against its recent level: slow 0.18 s, peak 6 s, gain 3), falling over 120 ms.
- Segments (Segments): channel 1 split at 250 Hz / 4 kHz; windows 50 / 12 / 3 ms; bass and mids start on a rising zero crossing searched over 8 ms; the treble as each column's signed peak; per-part gain toward 0.85 (treble 0.6), 0.4x-6x, reference max(peak (rise 80 ms, fall 1.5 s), 0.3 x the last ~8 s's peak); 256 held columns (rise 12 ms, fall 70 ms, 30 ms treble); drawn side by side at the spectrum's log positions (250 Hz at 36.6%, 4 kHz at 76.7% of the scope's width), Mocha peach / pink / mauve, tapering over 7% at each end, filled at 13%. Not blended across boundaries: each part is its own trace, meeting the next at the baseline.
- Traces carry width, fill, span and end fade; 0.1's traces keep the panel's width, 0.3 fill, the full lane and their kind's fade.
Checked on headless captures (owner's config): the kick's slow waves and the clap's burst show in both styles (Calm's ghost flashes on the clap; Segments' bass part carries the kick, its mids the clap). Side-by-sides in media-src/proto/scope-styles/.
