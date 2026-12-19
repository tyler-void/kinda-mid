---
id: "01MA6VS0CSHBCK63QFJ6QX8N3X"
kind: "decision"
summary: "beat tracking Phase 0: Live Zero exports to ONNX exactly, but a cache-free pass is far too slow to run per frame"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "tools/beat-export/"
supersedes: "01MA6V0Q58SJR7M745W6G1M5BD"
rejected:
  - "the repo's KV-cache path: it exports (8.93 MB) but differs from torch by ~8 logits at the very frame it was traced on, and it would not be fast enough anyway (torch 83 ms per step on 4 threads; it still recomputes every convolution and projection)"
  - "one pass per 20 ms frame with the cache-free model: 262 ms (1 thread) / 106 ms (4 threads) per pass, 5-13x over budget"
---

Owner's Phase 0 brief, 2026-12-19; measured on the i7-11800H with onnxruntime 1.32.0. Everything reproducible from tools/beat-export/ (README.md lists the commands).

**Model**: Beat This! Live Zero (CPJKU/beat_this_live @ 353065f, MIT code and weights), 2,099,960 parameters, 6 causal layers, 256-frame sliding-window attention, label shift -3. Exported without the KV cache as live_zero.onnx (10.21 MB, opset 17): log-mel [1, 512, 128] in, beat and downbeat logits [1, 512] out. Its flex_attention cannot be traced; common.py swaps in scaled_dot_product_attention with the same boolean mask (max abs diff 2.9e-6), and ONNX Runtime matches torch within 1.2e-5 on real audio.

**Parity**: in the repo's sliding-window loop (new frame at index 508 of 512, last 3 kept zero), ONNX matches `emulated_streaming_predict` on the published model within 2.6e-5 on 30 s of three songs, with identical picked beats and downbeats (shifted_causal_local_max, lookahead 1).

**Speed is the blocker**: one 512-frame pass takes 262 ms on 1 thread and 106 ms on 4 (median), against 20 ms per frame. 89% of a pass is the frontend, whose partial transformers attend over time once per frequency row (32 + 16 + 8 rows). Measured way out: one pass every N frames, reading the N newest logits, picked the same 65 of 65 beats as per-frame streaming for N = 4 and 8 (not 16), at N x 20 ms more latency; at N = 8, 4 threads use ~106 ms per 160 ms. Not exact: older frames in a hop differ by up to 0.83 logits (median ~0.02), since the stacked attention reaches past the window's left edge and a frame inside a hop has real frames after it rather than the zero padding.

**Song change** (1 s of digital silence between songs; locked = 4 consecutive picked beats within 70 ms of B's reference): Life Is Good -> My Heart locked at 0.86 s and My Heart -> 半生雪 at 0.48 s after B starts, i.e. on B's first beat, with the window kept and with it cleared at the silence alike. So Phase 1 needs no reset on silence for lock-on; whether to reset for other reasons is open. Not measured: crossfades without silence, songs at nearly the same tempo.

**Preprocessing** for Phase 1 (from LogMelSpect / signal2spect): mono mean, soxr HQ to 22050 Hz, torchaudio MelSpectrogram (n_fft 1024, win 1024 periodic Hann, hop 441, centred with reflect padding, f_min 30, f_max 11000, 128 Slaney mels, norm None, normalized frame_length, power 1), transpose to [frames, 128], log1p(1000 x); 50 fps.

**Fixture** (tools/beat-export/fixture/, committed, raw LE f32, described in meta.json): 512 frames of the README's ACE-Step demo track from 25 s with its 22.05 kHz audio, log-mel and the ONNX and torch logits (14 beats, 0.70 s apart).

**Versions**: beat_this_live's requirements.txt pins torch 2.3.1, which lacks the flex_attention its model imports; the tool uses its requirements.lock.txt (torch 2.7.0) with soxr >= 0.5, since the lock's soxr 0.3.7 cannot import beside numpy 2.

**The paper agrees: the cost is the model, not the export.** Juhász, Widmer and Schlüter, "Beat This! Live - Online Beat and Downbeat Tracking by Predicting the Future" (arXiv 2611.34277, ISMIR 2026): the authors develop "a competitive online model (but not yet a real-time implementation)" (Introduction), and conclude that "an actual real-time implementation was outside the scope of this work": to process individual frames with minimal overhead "the intermediate representations of the model's convolutions and transformers need to be cached and reused, ideally in a compiled language" (Conclusion). Their RTF 0.05 for Live Zero (one thread of a Ryzen 5 7600, spectrogram and postprocessing included, GTZAN) is total processing time over audio duration, i.e. audio processed window by window, not one pass per frame; 262 ms per 512-frame (10.24 s) pass here is an RTF of ~0.026 counted that way. Table 4 there: Live Zero beat F1 85.9, downbeat F1 72.2, latency -17 ms; BeatNet+ 80.6 / 56.5, 20 ms, RTF 0.06.
