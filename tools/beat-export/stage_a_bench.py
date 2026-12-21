"""Stage A (2026-12-21): Live Zero on one execution provider and one window length.

    python stage_a_bench.py EP LENGTH MODE [--seconds S]   # in .venv-webgpu, or .venv-gpu for cuda
    EP: cpu | webgpu-dgpu | webgpu-igpu | cuda       MODE: pass | paced4 | paced8 | stream

pass:   300 passes back to back after 30 warm-up passes: median, p90 (numpy in and out).
pacedN: one pass every N frames (N x 20 ms) for --seconds; process CPU (cores and % of all
        threads), pass median/p90, late passes; for every run, which GPU device files the process
        holds open (/dev/nvidia*, /dev/dri/*) and the 3060's runtime power state.
stream: the three excerpts one frame per pass (common.stream's loop), logits saved for stage_a_compare.py.
Prints one JSON line. CPU sessions use 4 threads (the earlier rounds'); GPU sessions 1 thread.
"""

import argparse
import json
import os
import pathlib
import resource
import time

import numpy as np
import onnxruntime as ort

MODELS = pathlib.Path(__file__).resolve().parent
HERE = MODELS / "results" / "stage_a"
FPS, TOLERANCE = 50, 3
PCI = {"webgpu-dgpu": "0000:01:00.0", "webgpu-igpu": "0000:00:02.0"}
DGPU_POWER = pathlib.Path("/sys/bus/pci/devices/0000:01:00.0/power/runtime_status")


def session(ep, length):
    path = str(MODELS / f"live_zero_{length}.onnx")
    options = ort.SessionOptions()
    options.inter_op_num_threads = 1
    options.intra_op_num_threads = 4 if ep == "cpu" else 1
    if ep == "cpu":
        s = ort.InferenceSession(path, options, providers=["CPUExecutionProvider"])
    elif ep == "cuda":
        ort.preload_dlls()
        s = ort.InferenceSession(path, options, providers=["CUDAExecutionProvider"])
    else:
        import onnxruntime_ep_webgpu as webgpu

        ort.register_execution_provider_library("webgpu", webgpu.get_library_path())
        devices = [d for d in ort.get_ep_devices() if d.ep_name == "WebGpuExecutionProvider"
                   and d.device.metadata.get("pci_bus_id") == PCI[ep]]
        assert len(devices) == 1, [(d.ep_name, dict(d.device.metadata)) for d in ort.get_ep_devices()]
        options.add_provider_for_devices(devices, {})
        # No silent CPU fallback for whole nodes: the session fails instead of quietly running there.
        s = ort.InferenceSession(path, options)
    providers = s.get_providers()
    want = {"cpu": "CPUExecutionProvider", "cuda": "CUDAExecutionProvider"}.get(ep, "WebGpuExecutionProvider")
    assert providers[0] == want, providers
    return s, providers


def cpu_time():
    u = resource.getrusage(resource.RUSAGE_SELF)
    return u.ru_utime + u.ru_stime


def open_gpu_files():
    held = set()
    for fd in os.listdir("/proc/self/fd"):
        try:
            target = os.readlink(f"/proc/self/fd/{fd}")
        except OSError:
            continue
        if target.startswith("/dev/nvidia") or target.startswith("/dev/dri/"):
            held.add(target)
    return sorted(held)


def run_pass(ep, length):
    s, providers = session(ep, length)
    x = np.random.default_rng(0).random((1, length, 128), dtype=np.float32) * 3
    for _ in range(30):
        s.run(None, {"logmel": x})
    times = []
    for _ in range(300):
        t0 = time.perf_counter()
        s.run(None, {"logmel": x})
        times.append((time.perf_counter() - t0) * 1000)
    t = np.asarray(times)
    return {"providers": providers[:2], "median_ms": round(float(np.median(t)), 2),
            "p90_ms": round(float(np.percentile(t, 90)), 2), "devices": open_gpu_files()}


def run_paced(ep, length, hop, seconds):
    s, providers = session(ep, length)
    spect = np.load(HERE / "excerpts" / "victory_lap_five.npy")
    window = np.zeros((1, length, 128), dtype=np.float32)
    real = length - TOLERANCE
    for _ in range(10):
        s.run(None, {"logmel": window})
    period = hop / FPS
    power = {}
    c0, t0 = cpu_time(), time.perf_counter()
    deadline, frame, passes, late = t0, 0, [], 0
    while time.perf_counter() - t0 < seconds:
        at = frame % (len(spect) - hop)
        window[0, : real - hop] = window[0, hop:real]
        window[0, real - hop : real] = spect[at : at + hop]
        start = time.perf_counter()
        s.run(None, {"logmel": window})
        passes.append((time.perf_counter() - start) * 1000)
        state = DGPU_POWER.read_text().strip()
        power[state] = power.get(state, 0) + 1
        frame += hop
        deadline += period
        now = time.perf_counter()
        if now < deadline:
            time.sleep(deadline - now)
        else:
            late += 1
    wall, used = time.perf_counter() - t0, cpu_time() - c0
    p = np.asarray(passes)
    return {"providers": providers[:2], "hop": hop, "seconds": round(wall, 1), "passes": len(p),
            "cpu_cores": round(used / wall, 3), "cpu_pct_of_threads": round(used / wall / os.cpu_count() * 100, 2),
            "median_ms": round(float(np.median(p)), 2), "p90_ms": round(float(np.percentile(p, 90)), 2),
            "max_ms": round(float(p.max()), 1), "late": late,
            "first_min_median": round(float(np.median(p[: int(60 / period)])), 2),
            "last_min_median": round(float(np.median(p[-int(60 / period):])), 2),
            "devices": open_gpu_files(), "dgpu_power": power}


def run_stream(ep, length):
    s, providers = session(ep, length)
    real = length - TOLERANCE
    out = {}
    for path in sorted((HERE / "excerpts").glob("*.npy")):
        spect = np.load(path)
        window = np.zeros((1, length, 128), dtype=np.float32)
        beat = np.empty(len(spect), dtype=np.float32)
        downbeat = np.empty(len(spect), dtype=np.float32)
        for t, frame in enumerate(spect):
            window[0, : real - 1] = window[0, 1:real]
            window[0, real - 1] = frame
            b, d = s.run(None, {"logmel": window})
            beat[t], downbeat[t] = b[0, real - 1], d[0, real - 1]
        out[f"{path.stem}_beat"], out[f"{path.stem}_downbeat"] = beat, downbeat
    target = HERE / "logits" / f"{ep}_{length}.npz"
    target.parent.mkdir(exist_ok=True)
    np.savez(target, **out)
    return {"providers": providers[:2], "saved": str(target), "devices": open_gpu_files()}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("ep")
    parser.add_argument("length", type=int)
    parser.add_argument("mode")
    parser.add_argument("--seconds", type=float, default=60.0)
    args = parser.parse_args()
    if args.mode == "pass":
        result = run_pass(args.ep, args.length)
    elif args.mode.startswith("paced"):
        result = run_paced(args.ep, args.length, int(args.mode[5:]), args.seconds)
    else:
        result = run_stream(args.ep, args.length)
    print(json.dumps({"ep": args.ep, "length": args.length, "mode": args.mode, **result}), flush=True)


if __name__ == "__main__":
    main()
