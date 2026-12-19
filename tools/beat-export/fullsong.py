"""Live Zero over whole songs, on the GPU: the reference beats and downbeats for a song's
sections. Three steps, because ONNX Runtime's CUDA build and torch (the mel front end and the
peak picking) live in different environments:

    uv run python fullsong.py mel SONG OUT.mel.npy               # this project's environment
    python fullsong.py run OUT.mel.npy OUT.act.npz [--from S --seconds S] [--cpu]
                                                                 # an env with onnxruntime-gpu
                                                                 # (--cpu: any onnxruntime, ~7x slower)
    uv run python fullsong.py pick OUT.act.npz OUT.json          # this project's environment

`run` streams exactly as common.stream does (one pass per 20 ms frame, 512-frame window, the
new frame read back at 508), on the CUDA execution provider. Times in OUT.json are seconds from
the song's start.
"""

import argparse
import json
import pathlib
import time

import numpy as np

HERE = pathlib.Path(__file__).resolve().parent
WINDOW, TOLERANCE, FPS = 512, 3, 50  # as common.py


def mel(song, out):
    import common

    spect = common.logmel(common.resampled(song), common.SAMPLE_RATE).numpy()
    np.save(out, spect.astype(np.float32))
    print(f"{out}: {len(spect)} frames ({len(spect) / FPS:.1f} s)")


def run(mel_path, out, start=0.0, seconds=None, cpu=False):
    import onnxruntime as ort

    if not cpu:
        ort.preload_dlls()
    spect = np.load(mel_path)
    a = int(round(start * FPS))
    spect = spect[a : a + int(round(seconds * FPS))] if seconds else spect[a:]
    if cpu:
        options = ort.SessionOptions()
        options.intra_op_num_threads = 4
        session = ort.InferenceSession(str(HERE / "live_zero.onnx"), options, providers=["CPUExecutionProvider"])
    else:
        session = ort.InferenceSession(str(HERE / "live_zero.onnx"), providers=["CUDAExecutionProvider"])
        assert session.get_providers()[0] == "CUDAExecutionProvider", session.get_providers()
    # common.stream, copied (common imports torch, which this environment has not).
    real = WINDOW - TOLERANCE
    window = np.zeros((1, WINDOW, spect.shape[1]), dtype=np.float32)
    beat = np.empty(len(spect), dtype=np.float32)
    downbeat = np.empty(len(spect), dtype=np.float32)
    t0 = time.perf_counter()
    for t, frame in enumerate(spect):
        window[0, : real - 1] = window[0, 1:real]
        window[0, real - 1] = frame
        b, d = session.run(None, {"logmel": window})
        beat[t], downbeat[t] = b[0, real - 1], d[0, real - 1]
    wall = time.perf_counter() - t0
    np.savez(out, beat=beat, downbeat=downbeat, start=start)
    print(f"{out}: {len(spect)} passes in {wall:.1f} s ({1000 * wall / max(1, len(spect)):.1f} ms each)")


def pick(act, out):
    from parity import picked

    data = np.load(act)
    beats, downbeats = picked(data["beat"], data["downbeat"])
    start = float(data["start"])
    result = {"from": start, "beats": (beats + start).tolist(), "downbeats": (downbeats + start).tolist(),
              "times": "seconds from the song's start"}
    pathlib.Path(out).write_text(json.dumps(result))
    print(f"{out}: {len(beats)} beats, {len(downbeats)} downbeats")


def main():
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="step", required=True)
    m = sub.add_parser("mel")
    m.add_argument("song")
    m.add_argument("out")
    r = sub.add_parser("run")
    r.add_argument("mel")
    r.add_argument("out")
    r.add_argument("--from", dest="start", type=float, default=0.0)
    r.add_argument("--seconds", type=float)
    r.add_argument("--cpu", action="store_true", help="CPU execution provider, 4 threads")
    p = sub.add_parser("pick")
    p.add_argument("act")
    p.add_argument("out")
    args = parser.parse_args()
    if args.step == "mel":
        mel(args.song, args.out)
    elif args.step == "run":
        run(args.mel, args.out, args.start, args.seconds, args.cpu)
    else:
        pick(args.act, args.out)


if __name__ == "__main__":
    main()
