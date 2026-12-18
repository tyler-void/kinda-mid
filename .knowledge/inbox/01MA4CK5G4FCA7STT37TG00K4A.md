---
id: "01MA4CK5G4FCA7STT37TG00K4A"
kind: "invariant"
summary: "a theme palette's stops are empty or complete; changing a palette's size changes what existing theme files decode to"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "src/persistence/palette.rs"
  - "src/visuals/palettes.rs"
  - "src/persistence/theme.rs"
---

`PaletteSettings::decode` fits stored stops to the visual's palette (`palettes.rs`, one `palette!` per visual): a theme's `stops` list is either empty (use the defaults) or has exactly one colour per label.

So adding or removing an entry in a visual's `palette!` (for example a new "Line" colour for the spectrum) changes how every existing theme file for that visual is read. Any new colour slot needs an explicit compatibility path for old themes with the previous stop count, or it belongs in a separate field.
