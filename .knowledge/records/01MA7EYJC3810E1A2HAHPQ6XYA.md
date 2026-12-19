---
id: "01MA7EYJC3810E1A2HAHPQ6XYA"
kind: "decision"
summary: "ChordColours: the backdrop's lights take the chord's root and its circle-of-fifths neighbours"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/halo.rs"
  - "src/dsp.rs"
  - "src/visuals/spectrum/state.rs"
  - "src/persistence/schema.rs"
  - "src/ui/config.rs"
  - "src/ui/visuals.rs"
  - "src/ui/app/windowing.rs"
rejected:
  - "a frequency-to-hue rainbow, the usual visualizer mapping: every colour at once; the circle of fifths keeps the three lit colours analogous"
---

Desk delta 8 (docs/design/desk-deltas.md), built by a delegated agent and reviewed 2026-12-19. Main-window option `chroma` (the config page's 'Chord colours', shown with a lit backdrop), off by default. dsp::chroma maps the spectrum's unweighted bins 65 Hz-4.2 kHz to 12 pitch classes (sqrt power); halo.rs smooths it (0.6 s), scores roots as 1.5 x root + fifth + max(third), keeps the current root unless another beats it by 12%, and eases the five lights (root, next fifth, their mix, previous fifth, fifth after next; 0.1's alphas) toward the chord's colours, 95% of the way in 2.5 s. Silence holds the last root; the option off is exactly 0.1's colours. Checked on headless captures: on Flower In A Hurricane the wax turns to Mocha teal, sky and sapphire neighbours. Side-by-sides in media-src/proto/chord-colours/.
