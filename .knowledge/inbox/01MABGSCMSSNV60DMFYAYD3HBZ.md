---
id: "01MABGSCMSSNV60DMFYAYD3HBZ"
kind: "decision"
summary: "on the open floor silence counts as sunk: capture-floor bands rest faded, the last 6 dB lead down"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "src/visuals/spectrum/state.rs"
  - "src/visuals/spectrum/render.rs"
  - "src/visuals/render/common.rs"
  - "docs/design/desk-deltas.md"
spec: "docs/design/desk-deltas.md"
rejected:
  - "sink only non-finite levels, as first described: at the top octave a finite level just above the capture floor draws on the floor, so the line would flicker and smooth mode's easing would pop at the switch"
  - "change the capture floor or the easing for every layout: 0.1's stacked layout must stay exactly as it is"
---

On the owner's report (2026-12-21): on the open floor the spectrum line sometimes lay flat along its floor, bounced up, lay flat again, then sagged and faded. A band at or under the capture floor is unknown (NEG_INFINITY in smooth mode); both point builders in src/visuals/spectrum/state.rs drew it at y = 0, on the floor at full strength, while a finite level just under the display floor sank below it into the open floor's fade. Now, on the open floor only (FloorRest with sunk = Some), an unknown level rests at the fade's full depth (render's SINK_DEPTH over the plot's height), and a known level within SINK_MARGIN_DB (6 dB) of the capture floor is drawn proportionally toward that depth. The margin is needed because the capture floor sits below the display floor by the tilt's lift (about 18 dB at the top octave at 4.5 dB/octave): there a finite level just above the capture floor draws on the floor itself, so sinking only NEG_INFINITY would flicker between the floor and nothing, and smooth mode's easing (which falls to the capture floor, then turns NEG_INFINITY) would pop. With it, a band easing into silence falls steadily through the fade and is already at full depth when it turns NEG_INFINITY (test: no rise, largest step under 0.3 of the depth). The stacked layout is unchanged, NaN bins included. The renderer also cuts sunk segments at the fade's depth and splits them inside it (src/visuals/render/common.rs sunk_pieces), so a long steep segment no longer carries the fade's alpha past its depth. Checked on headless captures of the owner's config: River Flows In You's fading ending (3:25-3:45; quiet passage and top octave), Life Is Good at 1:00; media-src/proto/open-floor-fixes/river-end-floor-before-after.png.
