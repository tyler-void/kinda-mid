"""Time one 512-frame pass of live_zero.onnx with ONNX Runtime on the CPU, 1 and 4 threads.

    uv run python bench.py [model.onnx]
"""

import platform
import sys
import time

import numpy as np
import onnxruntime as ort

import common


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else str(common.HERE / "live_zero.onnx")
    x = (np.random.default_rng(0).random((1, common.WINDOW, 128), dtype=np.float32) * 3)
    print(f"{path}: {common.HERE.joinpath(path).stat().st_size / 1e6:.2f} MB, onnxruntime {ort.__version__}, {platform.processor() or platform.machine()}")
    for threads in (1, 4):
        options = ort.SessionOptions()
        options.intra_op_num_threads = threads
        options.inter_op_num_threads = 1
        options.graph_optimization_level = ort.GraphOptimizationLevel.ORT_ENABLE_ALL
        session = ort.InferenceSession(path, options, providers=["CPUExecutionProvider"])
        for _ in range(20):
            session.run(None, {"logmel": x})
        times = []
        for _ in range(200):
            t0 = time.perf_counter()
            session.run(None, {"logmel": x})
            times.append((time.perf_counter() - t0) * 1000)
        times.sort()
        print(f"{threads} thread(s): median {times[100]:.2f} ms, p90 {times[180]:.2f} ms, best {times[0]:.2f} ms "
              f"(one pass per 20 ms frame: {times[100] / 20 * 100:.0f}% of a core's budget)")


if __name__ == "__main__":
    main()
