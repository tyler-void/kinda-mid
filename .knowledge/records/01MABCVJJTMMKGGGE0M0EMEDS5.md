---
id: "01MABCVJJTMMKGGGE0M0EMEDS5"
kind: "decision"
summary: "spectrum option band_colours: the line in the scope's segment colours, edges at 250 Hz and 4 kHz on its own axis"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "src/visuals/spectrum/render.rs"
  - "src/visuals/spectrum/state.rs"
  - "src/visuals/palettes.rs"
  - "src/visuals/render/common.rs"
  - "src/persistence/visuals.rs"
  - "src/ui/settings/spectrum.rs"
  - "docs/design/desk-deltas.md"
spec: "docs/design/desk-deltas.md"
rejected:
  - "colour the fill under the line by band too: three tinted washes stacked over the lava's own colours muddy the backdrop; the line alone carries the match"
  - "switch it on automatically with the scope's Segments style: couples two visuals' settings; a spectrum option keeps 0.1 the default and the choice visible"
---

At the owner's suggestion (2026-12-21): the scope's Segments style splits bass, mids and treble along x under their own frequencies, so the spectrum line above can carry the same colours. Option band_colours (spectrum, 'Band colours', line and smooth displays), off by default. Peach below 250 Hz, pink to 4 kHz, mauve above (the same SEGMENT_EDGES the scope uses), each edge a 14 px (of 1440) smoothstep blend; the line keeps its own alpha, and on the open floor the sink fade still applies. The edges are found on the spectrum's own axis by bisecting freq_at, so any frequency scale, range or reversed direction keeps them on the right frequencies; the scope assumes 20 Hz-20 kHz log, so the two line up when the spectrum shows that. Only the line changes: fill, keyline and afterglow keep their colours. The three colours now live once, as palettes::BAND_COLORS, used by the scope, the stereometer's field and the spectrum. Checked on headless captures of the owner's config (River Flows In You at 1:00, scope in Segments): media-src/proto/open-floor-fixes/river-10s-band-colours.png.
