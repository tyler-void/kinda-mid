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
uv run python stage_a_prep.py SONG SONG SONG  # Stage A: the excerpts' log-mel, for an env without torch
./stage_a_run.sh                           # Stage A: every device and window (.venv-webgpu, .venv-gpu)
uv run python stage_a_compare.py           # Stage A: each EP's logits and picks against the CPU EP's
```

`.venv-webgpu` is a plain venv with `onnxruntime onnxruntime-ep-webgpu numpy` (1.32.0 and 0.6.0
here). `stage_a_bench.py` names the two GPUs by PCI address (`0000:01:00.0` the RTX 3060,
`0000:00:02.0` the UHD), which are this laptop's.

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
   STFT scaled by 1/sqrt(n_fft) = 1/32 ("frame_length" normalisation; this README said
   1/sqrt(window energy) until 2026-12-28, which is 0.49 off the fixture), Slaney mel scale with no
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

## Stage A (2026-12-21): how the app runs the model

Which execution provider (EP) kinda-mid should run Live Zero on. ONNX Runtime 1.32.0; WebGPU is
Microsoft's plugin EP (`onnxruntime-ep-webgpu` 0.6.0, Vulkan). Each GPU run saw only its own Vulkan
driver (`VK_DRIVER_FILES`), so the device named is the one that worked. Accuracy: the three
30 s excerpts above, one frame per pass, against the CPU EP's logits and Live Zero's picks
(+-70 ms). Paced runs 60 s each; process CPU as a share of 16 threads.

| device, EP | window | back to back, median / p90 | paced hop 4 (80 ms): CPU, late | paced hop 8 (160 ms): CPU, late | max abs logit diff vs CPU | beats / downbeats F |
|---|---|---|---|---|---|---|
| RTX 3060, WebGPU | 256 | 10.9 / 12.6 ms | 1.5%, 0 of 750 | 0.7%, 0 of 375 | 5.9e-5 | 1.0 / 1.0 |
| | 384 | 17.6 / 18.5 | 1.4%, 0 | 0.8%, 0 | 1.6e-5 | 1.0 / 1.0 |
| | 512 | 16.3 / 18.7 | 1.3%, 0 | 0.9%, 0 (p90 52, max 123 ms) | 2.1e-5 | 1.0 / 1.0 |
| UHD iGPU, WebGPU | 256 | 68.4 / 82.7 | 1.2%, all 699 late | 0.6%, 1 of 375 (median 88 ms) | 6.0e-5 | 1.0 / 1.0 |
| | 384 | 127.8 / 207.0 | 0.6%, all late | 0.6%, 26 of 375 | 2.1e-5 | 1.0 / 1.0 |
| | 512 | 456.2 / 576.2 | all late | all late | not run (cannot run live) | |
| RTX 3060, CUDA | 256 | 7.0 / 8.7 | 0.7%, 0 | 0.4%, 0 | 0.013 | 1.0 / 1.0 |
| | 384 | 7.4 / 7.5 | 0.9%, 0 | 0.5%, 0 | 0.017 | 1.0 / 1.0 |
| | 512 | 10.5 / 12.3 | 1.1%, 0 | 0.5%, 0 | 0.014 | 1.0 / 1.0 |
| CPU, 4 threads | 256, 5 min at hop 8 | 46.5 / 55.9 | | 14.1% (2.25 cores), 5 of 1875 late; median 43.4 -> 46.2 ms over the 5 min | reference | reference |

- Every GPU path picks exactly the CPU EP's beats and downbeats. CUDA's logits drift ~1000x more
  than WebGPU's (perhaps TF32 on Ampere; not checked), without moving a pick.
- The iGPU runs live only at 256 frames, hop 8.
- **Picking a device does not pick the GPU** in plugin 0.6.0: with both Vulkan drivers visible, a
  session made for the UHD's `OrtEpDevice` ran on the 3060 (~90% utilisation) and held
  `/dev/nvidia*` open. Only `VK_DRIVER_FILES` (the Intel ICD alone) keeps the process off the 3060,
  so it could sleep (on battery: TLP sets runtime PM `auto` only there). Unexplained: the 3060 ran
  ~30% faster entered through the UHD's device entry (12.4 vs 17.9 ms at 384).

**Packaging** (read from ort's source at v2.0.0-rc.15):
- ort's `download-binaries` table has ONNX Runtime **1.31.0** with WebGPU for
  `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc` (pyke's builds; no build of our own).
  Cargo feature `webgpu`, `ort::ep::WebGPU`: device id, Dawn backend (Vulkan / D3D12), layout,
  graph capture, buffer cache modes, validation; **no adapter choice**. Its docs call the EP
  "experimental" and say it needs helper dylibs beside the binary (which ones: not checked).
- ort can also load a plugin EP at runtime: `Environment::register_ep_library(name, path)`, then
  `with_devices`. That is the path measured above; pyke's 1.31 build was not.
- Arch ships `onnxruntime-cpu` / `-cuda` / `-rocm` 1.32.0, no WebGPU build: the package would carry
  pyke's build in kinda-mid's own library directory (rpath), or depend on `onnxruntime-cpu` and
  carry the plugin. Windows: `onnxruntime.dll` from pyke's WebGPU build and its helper DLLs beside
  the exe, WebGPU on D3D12.

**Chosen (2026-12-21):** WebGPU through ort's `webgpu` feature (pyke's 1.31 build), a 256-frame
window, hop 8 by default; CUDA not now; the CPU an opt-in fallback only.

**Note added after Stage B step 1:** the 3060's paced figures above (hop 4 and hop 8, 15 ms or
so a pass) most likely ran with the GPU kept awake by something else at the time. Paced at hop 8,
an idle 3060 drops between passes to power states P5/P8 (median clock about 520 MHz), and a pass
then takes about 42 ms: re-measured under identical conditions, the plugin EP took 42.3 ms and
pyke's 1.31 build 44.4 ms. This is an inference; Stage A's GPU state cannot be replayed. The
back-to-back figures are unaffected.

## Stage B step 1 (2026-12-21): pyke's ONNX Runtime 1.31 WebGPU build matches

The harness: `ort` 2.0.0-rc.15 with `features = ["webgpu"]`, using pyke's downloaded build (no
build of our own), window 256, one frame per pass for the accuracy streams; the same three 30 s
excerpts and the fixture as Stage A. It lived in a scratch crate and is not committed.

| | back to back, median / p90 | paced hop 4 (80 ms): median / p90, CPU, late | paced hop 8 (160 ms): median / p90, CPU, late | vs pyke's CPU EP: max abs logit diff, beats / downbeats F |
|---|---|---|---|---|
| CPU EP, 4 threads | 43.8 / 50.9 ms | | | reference; matches Stage A's 1.32 CPU EP within 1.9e-5, F 1.0 / 1.0 |
| RTX 3060, WebGPU | 12.1 / 12.9 | 20.5 / 41.5, 1.5%, 0 of 750 | 42.1 / 49.3, 1.1%, 0 of 375 | <= 2.8e-5, 1.0 / 1.0 on the 3 excerpts and the fixture |
| UHD iGPU, WebGPU | 101.1 / 115.8 | 57.7 / 63.8, 1.3%, 57 of 750 late | 78.0 / 104.1, 0.7%, 0 of 375 | <= 4.3e-5, 1.0 / 1.0 on all 4 |

- **Parity: yes.** The same beats and downbeats as the CPU EP, and as Stage A, on every input and
  both GPUs. The fixture gives 14 beats and 5 downbeats on all three paths.
- **Timing:** the default (256 frames, hop 8) is live on both GPUs, 0 late passes, about 1% CPU.
  The UHD now copes at hop 4 most of the time (57 of 750 late, against all late with the plugin
  EP), though it is slower back to back (101 against 68 ms).
- **For the beat clock (step 2):** in steady use the 3060 sits clocked down, so a pass takes
  about 42 ms, not 12; plan for 40-50 ms of model latency (80-100 ms on the iGPU).

**Packaging, verified on the Linux build:**
- pyke's Linux WebGPU build is `libonnxruntime.a` (136 MB, linked into the binary statically) plus
  `libwebgpu_dawn.so` (12 MB), a shared library loaded at run time.
- `libwebgpu_dawn.so` has to ship with the binary and be found through an rpath; without one the
  binary does not find it.

## Stage B steps 2 to 4 (2026-12-28): live in the app

`src/beats/`: audio stamped with its capture time goes to a thread that resamples it, computes the
log-mel, runs `live_zero_256.onnx` on WebGPU every 8 frames and picks beats; a clock fits a grid
through the last 8 beats, votes on the bar, and the lit backdrop swells on the beats it predicts.

- **Parity:** the Rust path on the fixture's audio, on the RTX 3060 through WebGPU, is within
  2.3e-5 of `fixture_live.py`'s CPU logits at all 512 frames, with the same 14 beats.
- **A beat falls 40 ms after the model's peak** (`alignment.py`: 221 drum hits at known times, five
  tempos: mean 40.3 ms, sd 10.7). `picked` in these tools returns the peak's own frame, so its times
  are 40 ms early; the published code's `shift` of 3 would make them 20 ms late.
- **Self-check** at start: one pass over the fixture's first 253 frames against
  `fixture/selfcheck_256.f32` (CPU EP), at most 0.05 logits off, or beats stay off. The RTX 3060
  gives 1.7e-5, the UHD 1.5e-5.
- **On screen** (release build, 1720x1440 at 60 Hz, screen and sound recorded together, 36 hits of
  a known 103 BPM pattern, offset 0): the lava is 94% swollen 33 ms after a hit in the recording,
  where the oscilloscope reaches half its swing at 42 ms; following the bass it is at 89% at 100 ms.
- **Real songs** (40 s each from 1:00, the clock's prediction against the beat then heard, median):
  Empire State Of Mind 10 ms, Wii Theme 1 ms, First Of The Year 18 ms, 半生雪 10 ms. The bar holds
  every four beats through the Wii excerpt where the model's own downbeats wander.

| in the app, 30 s | a pass, median / p90 / max | repeated frames, beats off / on |
|---|---|---|
| RTX 3060 | 15.7 / 52.3 / 58.5 ms | 0 / 0 of 1319 |
| UHD iGPU alone, drawing too | 150.0 / 158.1 / 173.4 ms | 0 / 0 of 1319 |

A hop is 160 ms, so the UHD has almost nothing to spare. Beats cost about 0.15 of a CPU core.

## The fixture (`fixture/`, committed)

512 frames (10.24 s) of kinda-mid's README demo track from 25 s (the gap and the drop), an original
drumstep piece generated for kinda-mid with [ACE-Step 1.5](https://github.com/ACE-Music/ACE-Step-1.5)
(MIT; its output free to use). Raw little-endian float32, described in `fixture/meta.json`:
`audio_22050.f32` (225,351 samples), `logmel_512x128.f32` (row-major), and the beat and downbeat
logits of one `live_zero.onnx` pass (`*_onnx.f32`) and of the published model in torch
(`*_torch.f32`). 14 beats, 0.70 s apart (the track's half-time 87 BPM).
`beat_256_hop8.f32`, `downbeat_256_hop8.f32` and `selfcheck_256.f32` are the same clip through the
256-frame model as the app runs it (`fixture_live.py`).
