"""Does one pass every N frames give the same activations as one pass per frame? The model is
causal (causal convolutions, causal attention over a 256-frame window), so a frame's logit should
depend only on itself and the frames before it, wherever it sits in the window past ~260 frames.
If so, the app can run a pass every N frames and read the N newest logits: N times less compute,
up to N frames more latency.

    uv run python hop.py SONG [--from 60 --seconds 30]
"""

import argparse

import numpy as np
import onnxruntime as ort

import common
from parity import picked


def stream_hop(run, spect, hop):
    """Like common.stream, but the window advances `hop` frames per pass and the `hop` newest
    logits are read (the last pass may be short)."""
    real = common.WINDOW - common.TOLERANCE
    window = np.zeros((1, common.WINDOW, spect.shape[1]), dtype=np.float32)
    beat = np.empty(len(spect), dtype=np.float32)
    downbeat = np.empty(len(spect), dtype=np.float32)
    for t in range(0, len(spect), hop):
        new = spect[t : t + hop]
        n = len(new)
        window[0, : real - n] = window[0, n:real]
        window[0, real - n : real] = new
        b, d = run(window)
        beat[t : t + n], downbeat[t : t + n] = b[0, real - n : real], d[0, real - n : real]
    return beat, downbeat


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("song")
    parser.add_argument("--from", dest="start", type=float, default=60.0)
    parser.add_argument("--seconds", type=float, default=30.0)
    args = parser.parse_args()
    options = ort.SessionOptions()
    options.intra_op_num_threads = 4
    session = ort.InferenceSession(str(common.HERE / "live_zero.onnx"), options, providers=["CPUExecutionProvider"])
    run = lambda window: session.run(None, {"logmel": window})
    signal = common.resampled(args.song)
    a = int(args.start * common.SAMPLE_RATE)
    spect = common.logmel(signal[a : a + int(args.seconds * common.SAMPLE_RATE)], common.SAMPLE_RATE).numpy()
    ref_b, ref_d = common.stream(run, spect)
    ref_beats, _ = picked(ref_b, ref_d)
    for hop in (4, 8, 16):
        b, d = stream_hop(run, spect, hop)
        beats, _ = picked(b, d)
        same = len(beats) == len(ref_beats) and np.allclose(beats, ref_beats)
        print(f"one pass per {hop:2d} frames ({hop * 20} ms): max abs diff beat {np.abs(b - ref_b).max():.2e}, "
              f"downbeat {np.abs(d - ref_d).max():.2e}; beats {len(beats)} vs {len(ref_beats)} per frame, identical: {same}",
              flush=True)


if __name__ == "__main__":
    main()
