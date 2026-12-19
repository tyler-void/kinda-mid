# beat-export: Phase 0 of kinda-mid's beat tracking

Not shipped. This checks whether [Beat This! Live](https://github.com/CPJKU/beat_this_live) **Zero**
(CPJKU, MIT code and weights) can run inside kinda-mid through ONNX, before any Rust is written.

## Run

```sh
cd tools/beat-export
uv sync                                    # torch 2.7.0 (CPU), beat_this_live @ 353065f
curl -sL -u "xe57reQoRJzrw9N:" -o checkpoints/beat_this_live_zero.ckpt \
  https://cloud.cp.jku.at/public.php/webdav/beat_this_live_zero.ckpt   # the README's checkpoint link, 25.4 MB
uv run python export.py                    # live_zero.onnx, checked against torch
uv run python bench.py                     # one 512-frame pass, 1 and 4 threads
uv run python parity.py SONG SONG SONG     # ONNX vs the repo's emulated_streaming_predict
uv run python export_kv.py                 # the repo's KV-cache path, exported and checked
uv run python songchange.py SONG_A SONG_B  # lock-on after a song change, window kept vs cleared
uv run python hop.py SONG                  # one pass per N frames vs one per frame
uv run python fixture.py TRACK.flac        # the Rust parity fixture in fixture/
uv run python shorter.py SONG SONG SONG    # 256/320/384-frame windows vs 512
uv run python lzbeats.py SONG SONG SONG    # Live Zero's picks, saved to results/ (gitignored)
uv run python sustained.py SONG            # hop 8 on 4 threads, paced in real time for 5 minutes
python gpu_bench.py                        # in an env with onnxruntime-gpu[cuda,cudnn]: the CUDA EP
```

`checkpoint sha256: f95ddc8ce271dee67b1e14a883326017dbee95ef270ffb944a2af02733ab2ccd`. Songs for
parity and song changes are local and never committed.

**Versions.** beat_this_live's `requirements.txt` pins torch 2.3.1, but its model imports
`flex_attention` (torch >= 2.5), so this uses its `requirements.lock.txt` (torch/torchaudio 2.7.0,
numpy 2.2.6). The lock's soxr 0.3.7 is built against numpy 1 and cannot import beside numpy 2, so
soxr >= 0.5 (same libsoxr, same default HQ quality).

## The model as exported

- Live Zero: 2,099,960 parameters (8.40 MB as f32); `transformer_dim` 128, 6 layers, causal
  convolutions and attention, sliding-window attention of 256 frames, label shift -3 (it predicts
  3 frames early; its peak picking looks 1 frame ahead, `sclm_lookahead_size=1`).
- `live_zero.onnx`: **10.21 MB**, opset 17. Input `logmel` [1, 512, 128] float32 (10.24 s at 50 fps),
  outputs `beat` and `downbeat` [1, 512] logits. No KV cache.
- The cache-free attention is `flex_attention` with a block mask, which exporters cannot trace. The
  export swaps it (`common.py`) for `scaled_dot_product_attention` with the same boolean mask (key k
  visible to query q when q - 256 <= k <= q) at the same 1/sqrt(d) scale: max abs diff 2.9e-6 in
  torch, and ONNX Runtime matches torch's flex path within 2.9e-6 (random input) and 1.2e-5 (the
  fixture's real audio).

## Preprocessing (what Rust must reproduce)

From `beat_this/preprocessing.py` (`LogMelSpect`) and `inference.py` (`Audio2Frames.signal2spect`):

1. Mix to mono (mean of channels).
2. Resample to **22050 Hz** (soxr, HQ).
3. `torchaudio.transforms.MelSpectrogram(sample_rate=22050, n_fft=1024, hop_length=441, f_min=30,
   f_max=11000, n_mels=128, mel_scale="slaney", norm=None, normalized="frame_length", power=1)`:
   win_length 1024, periodic Hann window, **centred** STFT with reflect padding, magnitude (power 1),
   STFT scaled by 1/sqrt(window energy) ("frame_length" normalisation), Slaney mel scale with no
   filter normalisation.
4. Transpose to [frames, 128]; **log1p(1000 · x)**. Frames = 1 + samples // 441, 50 per second.

## Streaming (what Rust must reproduce)

From `emulated_streaming_predict`: a 512-frame window, the last `tolerance = 3` frames always
zero. Each step shifts the window left one frame, writes the new frame at index 508
(512 - 3 - 1), runs the model on the whole window and keeps the logits at index 508. Beats and
downbeats come from `Postprocessor("shifted_causal_local_max")` with `sclm_lookahead_size=1`
(`beat_this/model/postprocessor.py`, `shifted_causal_local_max`).

## Results (i7-11800H, onnxruntime 1.32.0, 2026-12-19)

**Speed: a cache-free pass is far too slow to run per frame.** One 512-frame pass:

| | median | p90 |
|---|---|---|
| 1 thread | 262 ms | 266 ms |
| 4 threads | 106 ms | 114 ms |

The streaming design needs one pass per 20 ms frame: 13x (1 thread) and 5x (4 threads) over
budget. In torch, 89% of a pass is the frontend (its partial transformers run time-attention per
frequency row, 32 + 16 + 8 rows, over the whole window); the transformer is 11%.

**That is the model, not the export.** The paper (Juhasz, Widmer, Schlüter, [arXiv 2611.34277](https://arxiv.org/abs/2611.34277),
ISMIR 2026) presents "a competitive online model (but not yet a real-time implementation)" and says
a real-time one needs "the intermediate representations of the model's convolutions and
transformers ... cached and reused, ideally in a compiled language". Its RTF 0.05 for Live Zero (one
thread of a Ryzen 5 7600) is processing time over audio duration, window by window, not a pass per
frame; 262 ms per 10.24 s window here is ~0.026 counted the same way.

**KV cache: exports, but is wrong and would not be fast enough.** The repo's cache path exports
(8.93 MB, 18 cache tensors in and out, checker ok) but differs from torch by ~8-9 logits even at
the frame it was traced on. The tracer flagged shape- and stride-dependent branches in the cache
path and the rotary offset (`frame_idx`, a Python int, frozen into the graph); the exact cause is
not isolated. It would not help anyway: that path still recomputes every convolution and
projection over the whole window, and in torch a warm cache step takes 206 ms (1 thread) / 83 ms
(4 threads), about 15% less than a cache-free pass.

**Parity: ONNX in the sliding window matches the repo's own streaming.** 30 s excerpts (1501
frames) from 60 s into three songs, vs `emulated_streaming_predict` on the published model
(flex_attention), its real-time sleep skipped:

| song | max abs diff, beat | max abs diff, downbeat | picked beats and downbeats |
|---|---|---|---|
| hip-hop (Life Is Good) | 9.5e-6 | 1.0e-5 | identical |
| grime (Victory Lap Five) | 1.6e-5 | 1.6e-5 | identical |
| Chinese ballad (半生雪) | 2.6e-5 | 1.1e-5 | identical |

**One pass every N frames** (`hop.py`, 30 s of Victory Lap Five): the picked beats are identical to
one pass per frame for N = 4 and 8 (65 of 65), not for N = 16. The activations are not identical:
the newest frame of each hop matches exactly, older ones differ (median ~0.02, max 0.83 logits),
growing once the window is full. So the model is not a pure function of a frame and its past within
the window: six stacked 256-frame attention layers reach past the window's left edge, and a frame
read from inside a hop has real frames after it where per-frame streaming has the zero padding.
At N = 8, 4 threads cost ~106 ms per 160 ms of audio, at up to 160 ms more latency.

**Song change** (`songchange.py`; 20 s of A, 1 s of digital silence, 30 s of B; locked = the first of
4 consecutive picked beats within 70 ms of B's reference beats, the reference being B streamed with
20 s of its own lead-in):

| A -> B | window kept | window cleared at the silence |
|---|---|---|
| Life Is Good -> My Heart (drumstep), B's first beat at 0.86 s | 0.86 s | 0.86 s |
| My Heart -> 半生雪 (ballad, soft percussion), B's first beat at 0.42 s | 0.48 s | 0.48 s |

In both, the beats lock onto B at its first beat, whether or not the window is cleared at the
silence: the activations follow the new onsets at once, and 20 s of the old song in the window does
not hold them back. Two pairs only, both with 1 s of digital silence between them; a crossfade with
no silence, or two songs at nearly the same tempo, is not measured.

## Round 2 (2026-12-19): shorter windows, GPU, BeatNet+, sustained CPU

**Shorter windows** (`shorter.py`; per pass; beats/downbeats F at +-70 ms against the 512-frame run
on the same three 30 s excerpts, not against true beats; these CPU times ran beside the GPU benchmark
and read ~15% slower than the round-1 benchmark):

| window | 1 thread | 4 threads | beats F | downbeats F |
|---|---|---|---|---|
| 256 (5.1 s) | 103 ms | 43.5 ms | 0.927 / 0.929 / 1.000 | 0.889 / 0.867 / 0.846 |
| 320 (6.4 s) | 149 ms | 61.7 ms | 0.963 / 0.954 / 1.000 | 0.762 / 0.839 / 0.952 |
| 384 (7.7 s) | 202 ms | 76.3 ms | 0.950 / 0.970 / 1.000 | 0.842 / 0.903 / 1.000 |
| 512 (10.2 s) | 299 ms | 123 ms | reference | reference |

**GPU** (`gpu_bench.py`, ONNX Runtime 1.32.0 CUDA EP, RTX 3060 Laptop, numpy in and out): 512 frames
15.2 ms median (p90 16.6), 384: 11.0, 320: 9.4, 256: 7.3 ms. Inside the 20 ms per-frame budget even at
512, at the cost of ~1 CPU core (the process, passes back to back) and the discrete GPU kept awake.
DirectML on Windows not measured: no Windows machine with a GPU here, and CI runners have none.

**BeatNet+** (mjhydri/BeatNet-Plus @ bb90eb0, generic weights, realtime mode with its particle filter;
measured locally only, in a scratch environment). **It has no licence** (no LICENSE file, nothing in the
README; its issue #4 "Add license to BeatNet-Plus" is open), so it is not used or shipped; a rebuild of
its particle filter from the published papers (not its code) is an option for the beat clock.
2.3-3.7 ms per 20 ms frame (particle filter ~2/3 of it), but ~7 CPU cores busy (44-48% of 16 threads,
thread pools spinning on tiny ops; one-thread limits not tried). Against Live Zero's picks: beats F
0.53 / 0.55 / 1.00 (70 vs 40 and 74 vs 65 beats on the two hip-hop excerpts: it counts at double the
tempo there), downbeats F 0.18 / 0.07 / 0.46. Without annotations this says they differ, not which is right.

**Sustained hop 8** (`sustained.py`, 4 threads, one 512-frame pass every 160 ms for 5 minutes): 3.80
cores = 23.7% of 16 threads (machine 34.4% busy in all); pass median 128 ms, p95 154, max 442; no
thermal drift (first minute 127.8, last 127.4); 127 of 1875 passes (6.8%) missed their slot.

## The fixture (`fixture/`, committed)

512 frames (10.24 s) of kinda-mid's README demo track from 25 s (the gap and the drop), an original
drumstep piece generated for kinda-mid with [ACE-Step 1.5](https://github.com/ACE-Music/ACE-Step-1.5)
(MIT; its output free to use). Raw little-endian float32, described in `fixture/meta.json`:
`audio_22050.f32` (225,351 samples), `logmel_512x128.f32` (row-major), and the beat and downbeat
logits of one `live_zero.onnx` pass (`*_onnx.f32`) and of the published model in torch
(`*_torch.f32`). 14 beats, 0.70 s apart (the track's half-time 87 BPM).
