---
id: "01MABBZ6JK1V762KJY4C4P1TQ9"
kind: "decision"
summary: "the stereometer's rim and the open floor's arc stay ink while L and R agree, red as they cancel; rim at most 3 px, 40%"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "src/visuals/stereometer/render.rs"
  - "docs/design/desk-deltas.md"
spec: "docs/design/desk-deltas.md"
rejected:
  - "keep the green and only lower the caps: still tinted the whole time, as a level meter that never says anything"
  - "drop the rim: it carries loudness and the out-of-phase warning, which no other part of the field shows"
---

On the owner's report (2026-12-21, from c3d9887): StereoField's rim was the loudest thing on screen, about 8 px of saturated green nearly all the time, because music's correlation is almost always positive and the rim tinted toward Corr + as L and R agreed. Now the rim is the palette's Corr Center (contour-ink) for any correlation at or above 0 and moves toward Corr - only as they cancel, by -correlation. Width 1.0 + 2 x loudness (was 1.2 + 7), alpha 0.18 + 0.22 x loudness (was 0.30 + 0.45): texture behind the scope, per the spec's hierarchy. The open floor's correlation arc (field off) follows the same rule: ink, alpha 0.10 + 0.22 x max(0, -correlation). Amends the StereoField and Layout records' colours and caps; the rest of them stands. Checked on headless captures of the owner's config (demo track at 0:56, River Flows In You at 1:00): before/after in media-src/proto/open-floor-fixes/.
