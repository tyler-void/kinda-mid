---
id: "01MAB9SFNE9DY834HW47B9E1NM"
kind: "decision"
summary: "the open floor's scope lane is 770-1190 of 1440, a loud swing ending above the stereometer's dome; amends Layout's 40%"
provenance:
  origin: "contemporaneous"
  date: "2026-12-21"
paths:
  - "src/ui/visuals.rs"
  - "docs/design/desk-deltas.md"
spec: "docs/design/desk-deltas.md"
rejected:
  - "keep the 40% lane and move it up whole (37%-77%): it would cover most of the spectrum's lower half"
  - "fit the scope between the spectrum's floor and the dome (56%-77%): halves the kick's waves, which 0.1's scope must keep"
  - "shrink the stereometer instead: the owner asked for the scope to move"
  - "680-1100 (baseline 62%), clear of the dome even at full scale: on screen it left about 120 px empty above the dome and read as too high"
---

On the owner's report (2026-12-21) that the scope overlapped the stereometer at full output. Layout placed the scope in the bottom 40% (baseline 80%), but the half-disc's radius is 330 of 1440, so its dome tops out at 77%: the scope's baseline sat inside it. The lane is now rows 770-1190 of a 1440-px-tall window (shares of the height, so any height), baseline 980 (68%). It is set by what music does, not by full scale: on the owner's screen a loud passage swings about half scale (±105 px), which now ends just above the dome's top (1110); only a near-full swing dips into it. A first try at 680-1100 (baseline 62%), clear of the dome even at full scale, read as too high. Full-scale waves are about 73% of the old height. The open floor's layers leave out zero-height spacers, since a FillPortion(0) child once kept the spectrum layer from drawing. Owner to check on screen.
