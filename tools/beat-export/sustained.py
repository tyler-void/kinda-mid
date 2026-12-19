"""Measurement 4: sustained CPU of Live Zero at hop 8 (one 512-frame pass every 160 ms) on 4 threads,
paced in real time for a while (default 5 minutes). The log-mel is precomputed (a song, looped),
so only the model's cost is measured.

    uv run python sustained.py SONG [--minutes 5 --hop 8 --threads 4]
"""

import argparse
import os
import resource
import time

import numpy as np
import onnxruntime as ort

import common


def machine_busy():
    with open("/proc/stat") as f:
        values = list(map(int, f.readline().split()[1:]))
    idle = values[3] + values[4]
    return sum(values) - idle, sum(values)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("song")
    parser.add_argument("--minutes", type=float, default=5.0)
    parser.add_argument("--hop", type=int, default=8)
    parser.add_argument("--threads", type=int, default=4)
    args = parser.parse_args()
    options = ort.SessionOptions()
    options.intra_op_num_threads = args.threads
    options.inter_op_num_threads = 1
    session = ort.InferenceSession(str(common.HERE / "live_zero.onnx"), options, providers=["CPUExecutionProvider"])
    spect = common.logmel(common.resampled(args.song), common.SAMPLE_RATE).numpy()
    window = np.zeros((1, common.WINDOW, 128), dtype=np.float32)
    real = common.WINDOW - common.TOLERANCE
    period = args.hop / common.FPS
    cores = os.cpu_count()

    usage = lambda: (lambda u: u.ru_utime + u.ru_stime)(resource.getrusage(resource.RUSAGE_SELF))
    c0, (busy0, total0), t0 = usage(), machine_busy(), time.perf_counter()
    passes, late, frame = [], 0, 0
    deadline = t0
    while time.perf_counter() - t0 < args.minutes * 60:
        new = spect[frame % (len(spect) - args.hop) : frame % (len(spect) - args.hop) + args.hop]
        window[0, : real - args.hop] = window[0, args.hop : real]
        window[0, real - args.hop : real] = new
        start = time.perf_counter()
        session.run(None, {"logmel": window})
        passes.append((time.perf_counter() - start) * 1000)
        frame += args.hop
        deadline += period
        now = time.perf_counter()
        if now < deadline:
            time.sleep(deadline - now)
        else:
            late += 1
    wall = time.perf_counter() - t0
    used = usage() - c0
    busy1, total1 = machine_busy()
    p = np.asarray(passes)
    print(f"{wall / 60:.1f} min, {len(p)} passes (one per {period * 1000:.0f} ms), {args.threads} threads: "
          f"process CPU {used / wall:.2f} cores = {used / wall / cores * 100:.1f}% of {cores} threads; "
          f"whole machine busy {(busy1 - busy0) / (total1 - total0) * 100:.1f}%; "
          f"pass median {np.median(p):.1f} ms, p95 {np.percentile(p, 95):.1f} ms, max {p.max():.1f} ms; "
          f"first minute median {np.median(p[: int(60 / period)]):.1f} ms, last minute {np.median(p[-int(60 / period):]):.1f} ms; "
          f"late passes {late}")


if __name__ == "__main__":
    main()
