"""Save Live Zero's picked beats and downbeats (512-frame window, one pass per frame) for song
excerpts, as the reference other detectors are compared with. Writes results/lz_<n>.json.

    uv run python lzbeats.py SONG [SONG ...] [--from 60 --seconds 30] [--out DIR]

Times in the output are seconds from --from.
"""

import argparse
import json
import pathlib

import onnxruntime as ort

import common
from parity import picked


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("songs", nargs="+")
    parser.add_argument("--from", dest="start", type=float, default=60.0)
    parser.add_argument("--seconds", type=float, default=30.0)
    parser.add_argument("--out", default=str(common.HERE / "results"), help="folder for lz_<n>.json")
    args = parser.parse_args()
    options = ort.SessionOptions()
    options.intra_op_num_threads = 4
    session = ort.InferenceSession(str(common.HERE / "live_zero.onnx"), options, providers=["CPUExecutionProvider"])
    run = lambda window: session.run(None, {"logmel": window})
    out = pathlib.Path(args.out)
    out.mkdir(exist_ok=True)
    for i, song in enumerate(args.songs):
        signal = common.resampled(song)
        a = int(args.start * common.SAMPLE_RATE)
        spect = common.logmel(signal[a : a + int(args.seconds * common.SAMPLE_RATE)], common.SAMPLE_RATE).numpy()
        beats, downbeats = picked(*common.stream(run, spect))
        path = out / f"lz_{i}.json"
        path.write_text(json.dumps({"song": song, "from": args.start, "seconds": args.seconds,
                                    "beats": beats.tolist(), "downbeats": downbeats.tolist()}))
        print(f"{path.name}: {song.split('/')[-1][:30]} {len(beats)} beats, {len(downbeats)} downbeats", flush=True)


if __name__ == "__main__":
    main()
