"""Measurement 2: one pass of each window length on ONNX Runtime's CUDA execution provider (RTX 3060
Laptop), numpy in and out (host-device copies included, as an app would do), and the process's
CPU while passes run back to back.

    python gpu_bench.py   # in an environment with onnxruntime-gpu[cuda,cudnn]
"""

import resource
import time

import numpy as np
import onnxruntime as ort

ort.preload_dlls()
CORES = 16
for length in (256, 320, 384, 512):
    path = f"live_zero_{length}.onnx"
    session = ort.InferenceSession(path, providers=["CUDAExecutionProvider"])
    assert session.get_providers()[0] == "CUDAExecutionProvider", session.get_providers()
    x = np.random.default_rng(0).random((1, length, 128), dtype=np.float32) * 3
    for _ in range(30):
        session.run(None, {"logmel": x})
    usage = lambda: (lambda u: u.ru_utime + u.ru_stime)(resource.getrusage(resource.RUSAGE_SELF))
    c0, t0, times = usage(), time.perf_counter(), []
    for _ in range(300):
        s = time.perf_counter()
        session.run(None, {"logmel": x})
        times.append((time.perf_counter() - s) * 1000)
    wall, cpu = time.perf_counter() - t0, usage() - c0
    times.sort()
    print(f"{length} frames: median {times[150]:.2f} ms, p90 {times[270]:.2f} ms per pass on CUDA; "
          f"process CPU while running back to back {cpu / wall:.2f} cores = {cpu / wall / CORES * 100:.1f}% of {CORES} threads", flush=True)
