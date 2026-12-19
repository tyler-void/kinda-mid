"""Parity: live_zero.onnx in the sliding-window loop vs the repo's emulated_streaming_predict (the
original model, flex_attention, its own loop) on local songs. Prints the max abs difference of
the beat and downbeat activations and whether the picked beats agree. Songs are not committed.

    uv run python parity.py SONG [SONG ...] [--from 60 --seconds 30]
"""

import argparse
import time

import numpy as np
import onnxruntime as ort
import torch

import beat_this.inference as inference
from beat_this.model.postprocessor import Postprocessor

import common


def picked(beat, downbeat):
    """Beat and downbeat times (s) from Live Zero's own peak picking, lookahead 1 frame."""
    post = Postprocessor(type="shifted_causal_local_max", fps=common.FPS)
    b, d = post(torch.from_numpy(beat)[None], torch.from_numpy(downbeat)[None], sclm_lookahead_size=1)
    # One array per batch item; there is one item.
    return np.asarray(b[0], dtype=float), np.asarray(d[0], dtype=float)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("songs", nargs="+")
    parser.add_argument("--from", dest="start", type=float, default=60.0)
    parser.add_argument("--seconds", type=float, default=30.0)
    parser.add_argument("--threads", type=int, default=4)
    args = parser.parse_args()
    torch.set_num_threads(args.threads)
    inference.time.sleep = lambda _seconds: None  # the repo's real-time pacing, skipped

    common.use_exportable_attention(False)  # the reference: the model as published
    model = common.model()
    options = ort.SessionOptions()
    options.intra_op_num_threads = args.threads
    session = ort.InferenceSession(str(common.HERE / "live_zero.onnx"), options, providers=["CPUExecutionProvider"])
    run = lambda window: session.run(None, {"logmel": window})

    for song in args.songs:
        signal = common.resampled(song)
        a = int(args.start * common.SAMPLE_RATE)
        excerpt = signal[a : a + int(args.seconds * common.SAMPLE_RATE)]
        spect = common.logmel(excerpt, common.SAMPLE_RATE)
        t0 = time.perf_counter()
        ref = inference.emulated_streaming_predict(model, spect[None], window_size=common.WINDOW, device="cpu", tolerance=common.TOLERANCE)
        t1 = time.perf_counter()
        beat, downbeat = common.stream(run, spect.numpy())
        t2 = time.perf_counter()
        db = np.abs(beat - ref["beat"].numpy()).max()
        dd = np.abs(downbeat - ref["downbeat"].numpy()).max()
        rb, rd = picked(ref["beat"].numpy(), ref["downbeat"].numpy())
        ob, od = picked(beat, downbeat)
        same = len(rb) == len(ob) and np.allclose(rb, ob) and len(rd) == len(od) and np.allclose(rd, od)
        print(f"{song.split('/')[-1][:40]:40s} {len(spect)} frames: max abs diff beat {db:.2e}, downbeat {dd:.2e}; "
              f"beats {len(rb)}/{len(ob)}, downbeats {len(rd)}/{len(od)} (ref/onnx), identical picks: {same}; "
              f"torch {t1 - t0:.0f} s, onnx {t2 - t1:.0f} s", flush=True)


if __name__ == "__main__":
    main()
