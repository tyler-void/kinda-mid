"""Measurement 1: Live Zero with a shorter input window (256, 320, 384 frames) vs 512. Exports each
length, times one pass (1 and 4 threads), then streams the same song excerpts per frame and
compares the picked beats with the 512-frame run (+-70 ms, F-measure).

    uv run python shorter.py SONG [SONG ...]
"""

import argparse
import time

import numpy as np
import onnxruntime as ort
import torch

import common
from parity import picked

LENGTHS = (256, 320, 384, 512)
TOLERANCE_S = 0.070


def export(length):
    path = common.HERE / f"live_zero_{length}.onnx"
    if not path.exists():
        common.use_exportable_attention(True)
        x = torch.rand(1, length, 128) * 3
        torch.onnx.export(common.Logits(common.model()), (x,), str(path), input_names=["logmel"],
                          output_names=["beat", "downbeat"], opset_version=17, dynamo=False)
    return path


def session(path, threads):
    options = ort.SessionOptions()
    options.intra_op_num_threads = threads
    options.inter_op_num_threads = 1
    return ort.InferenceSession(str(path), options, providers=["CPUExecutionProvider"])


def per_pass(path, length, threads):
    s = session(path, threads)
    x = np.random.default_rng(0).random((1, length, 128), dtype=np.float32) * 3
    for _ in range(10):
        s.run(None, {"logmel": x})
    times = []
    for _ in range(60):
        t0 = time.perf_counter()
        s.run(None, {"logmel": x})
        times.append((time.perf_counter() - t0) * 1000)
    return sorted(times)[30]


def f_measure(found, reference):
    if not len(found) or not len(reference):
        return 0.0
    hit = sum(np.min(np.abs(reference - b)) <= TOLERANCE_S for b in found)
    p, r = hit / len(found), hit / len(reference)
    return 2 * p * r / (p + r) if p + r else 0.0


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("songs", nargs="+")
    parser.add_argument("--from", dest="start", type=float, default=60.0)
    parser.add_argument("--seconds", type=float, default=30.0)
    args = parser.parse_args()
    paths = {length: export(length) for length in LENGTHS}
    for length in LENGTHS:
        print(f"{length} frames ({length / common.FPS:.2f} s): {paths[length].stat().st_size / 1e6:.2f} MB, "
              f"per pass {per_pass(paths[length], length, 1):.1f} ms (1 thread), "
              f"{per_pass(paths[length], length, 4):.1f} ms (4 threads)", flush=True)
    sessions = {length: session(paths[length], 4) for length in LENGTHS}
    for song in args.songs:
        signal = common.resampled(song)
        a = int(args.start * common.SAMPLE_RATE)
        spect = common.logmel(signal[a : a + int(args.seconds * common.SAMPLE_RATE)], common.SAMPLE_RATE).numpy()
        results = {}
        for length in LENGTHS:
            run = lambda w, s=sessions[length]: s.run(None, {"logmel": w})
            beats, downbeats = picked(*common.stream(run, spect, window_size=length))
            results[length] = (beats, downbeats)
        ref_b, ref_d = results[512]
        row = "; ".join(
            f"{length}: beats {len(b)} F {f_measure(b, ref_b):.3f}, downbeats {len(d)} F {f_measure(d, ref_d):.3f}"
            for length, (b, d) in results.items() if length != 512)
        print(f"{song.split('/')[-1][:28]:28s} 512: {len(ref_b)} beats, {len(ref_d)} downbeats | {row}", flush=True)


if __name__ == "__main__":
    main()
