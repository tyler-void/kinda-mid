---
id: "01MA6Y6DQ9Y58X4RWR88GFZNDD"
kind: "decision"
summary: "beat tracking round 2: Live Zero is the detector; BeatNet+ unlicensed, measured only; GPU fits per frame"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "tools/beat-export/"
rejected:
  - "BeatNet+ (mjhydri/BeatNet-Plus): no licence at all (issue #4 asking for one is open), so its code and weights cannot go into a GPL release; a port would be a derivative. Its particle filter may be rebuilt from the published papers, clean-room, without reading its code"
  - "a shorter window as the fix for CPU cost: 256 frames still takes 43.5 ms on 4 threads, twice the per-frame budget, and loses downbeat agreement (F 0.85-0.89 vs 512)"
---

Owner's call 2026-12-19: Live Zero (MIT) is the beat detector. Measured on the i7-11800H (all in tools/beat-export/README.md, Round 2):

- **GPU** (ONNX Runtime CUDA EP, RTX 3060 Laptop): a 512-frame pass in 15.2 ms median (p90 16.6), so one pass per 20 ms frame fits; costs ~1 CPU core and keeps the discrete GPU awake (the owner's logbook notes ~10 W on battery when it cannot sleep). 256 frames: 7.3 ms.
- **CPU, hop 8** (one pass per 160 ms, 4 threads, 5 minutes paced): 23.7% of 16 threads, pass median 128 ms, p95 154, 6.8% of passes late. Borderline.
- **Shorter windows** cut CPU roughly in proportion (256: 43.5 ms on 4 threads) and agree with the 512 run on beats (F 0.93-1.00) better than on downbeats (F 0.76-1.00).
- **BeatNet+**, for comparison only: 2.3-3.7 ms per frame but ~7 cores busy; double tempo against Live Zero on two hip-hop excerpts. Unlicensed: not used.

So Phase 1 has two workable paths: the GPU per frame, or CPU hop 8 with ~160 ms more latency and occasional late passes; a stateful incremental model (the paper's caching) would remove the trade.
