---
id: "01MA6FC9XF87K2WYF0XHKXY2PB"
kind: "decision"
summary: "README media: a HiDPI still as the hero, and the motion as an H.264 mp4 uploaded as a GitHub attachment, never committed"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "scripts/readme-media.sh"
  - "README.md"
  - ".gitignore"
rejected:
  - "animated WebP hero (the 2026-12-18 one was 720 px, 15 fps): sharp and smooth enough needed 56 MB at 1440 px / 30 fps / q90 for 9 s; under 8 MB only at 960 px and q75"
  - "animated AVIF: 11 MB for the same 9 s, and only Chrome 93+, Firefox 114+, Safari 17+"
  - "a video committed to the repo and linked by path: GitHub does not render it as a player"
  - "<video src=user-attachments URL>: since about 2026-10-10 GitHub's media-src CSP blocks it for signed-in viewers; and GitHub strips autoplay/loop from README video anyway"
---

Owner's call, 2026-12-19. Only an uploaded attachment URL (https://github.com/user-attachments/assets/<uuid>) renders as a player, and only alone on its own line, with no HTML. Evidence: https://github.com/orgs/community/discussions/19403, https://github.com/diegomarino/pressedslip/pull/35, https://github.com/RealZST/HarnessKit/pull/156. Attachments: video at most 10 MB on a free plan, mp4/mov/webm (H.264 recommended); images PNG/GIF/JPEG/SVG. Upload is by drag-and-drop in the github.com web editor, by the owner.

Why the sizes: the lava backdrop barely compresses (see the gotcha on its grain and wax). So the hero is one frame at full capture size (1720x1440 PNG, about 2.2 MB, shown at 860 px on a 2x screen), and the video spends its 10 MB on 30 fps and 1280 px.

`scripts/readme-media.sh`: `record` (wf-recorder, constant 60 fps; `h264_vaapi` qp 16 by default, since lossless libx264rgb repeated ~17% of frames at 1720x1440 here; `--audio=DEVICE`, never `-a DEVICE`), `check` (counts near-identical consecutive frames: `-r` fills drops with duplicates, so the frame count cannot show them), `sheet`, `still T`, `video` (two-pass libx264 slow to `TARGET` bytes, default 9.5 MB; BT.709 tags; faststart). Raw takes live in the ignored `media-src/`.

2026-12-19 take: Life Is Good from 83 s (chosen by yt-dlp's most-replayed heatmap and measured bass attacks, mid and treble swing), no audio (not free to publish). Two-pass at 9.5 MB: 42 s at 1777 kb/s gave SSIM 0.928, 24 s at 3103 kb/s 0.938; both drop the grain.

**Uploading (2026-12-19):** Issues are disabled on this repo, so there is no issue box to drop files into. The README web editor (`/edit/main/README.md`) has the same "Attach files" input; uploading writes the URL into the editor, and closing the tab discards the edit, so nothing is committed. Uploaded but not yet in any published page, an asset answers 404 to anonymous requests and resolves only for the signed-in owner (checked with curl and in the browser); expect it to become public once the README that uses it is on GitHub, and check with `curl -sIL <url>` after pushing. Current: still `https://github.com/user-attachments/assets/4e7aeb68-a0db-4dbf-b16d-5f39956874fa` (PNG 1720x1440), video `https://github.com/user-attachments/assets/f8029c2a-44d0-4f8e-be4b-3f1772c5ae89` (24 s, 1280x1072, 30 fps).
