---
id: "01MA6E9R3QYEH4XBACEK2JYNCR"
kind: "gotcha"
summary: "the lava backdrop barely compresses: fixed grain under drifting translucent wax costs about 35 Mbit/s of H.264 at CRF 18"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/render/shaders/halo.wgsl"
  - "scripts/readme-media.sh"
---

Measured 2026-12-19 on a 1720x1440 60 fps capture of the stacked lava window (42 s): H.264 CRF 18 slow = 184 MB; animated WebP 1440 px, 30 fps, quality 90, 9 s = 56 MB. A temporal denoise saved only 8%, so frame-to-frame noise is not the cost: the grain is pixel-locked and static (a crust-only patch changes by ~0.01-0.06 grey levels per frame), but it shows through the translucent wax, which drifts over most of the window, so the encoder re-codes grain texture wherever wax moves (INFERRED). The treble glints also reseed the whole window 9 times a second (`floor(time * 9.0)` in the speck hash), a spike every ~7th frame.

A lossless capture (libx264rgb crf 0 ultrafast, ~735 Mbit/s) repeats 17% of frames on this machine; `h264_vaapi` qp 16 repeats 0.3%. wf-recorder's `-r` fills drops with duplicates, so check repeated frames, not the frame count.

The numbers above were measured before the same day's changes (grain moved to an overlay over every layer, glints only on lit surfaces, `WAX` 0.5 -> 0.38) and were not re-measured as CRF figures. After them, the two-pass README video at 1280 px / 30 fps drops the grain entirely at 2-3 Mbit/s.
