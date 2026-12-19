"""Song change: song A, ~1 s of silence, then song B, through live_zero.onnx in the sliding window.
How long after B starts do the beats lock onto B, with the window kept, and with it cleared when
sound returns after the silence?

Locked: the first of 4 consecutive picked beats that each land within 70 ms of B's reference
beats. The reference is the same stretch of B streamed with 20 s of B's own lead-in, so the model
is warm. Songs are local and not committed.

    uv run python songchange.py SONG_A SONG_B
"""

import argparse

import numpy as np
import onnxruntime as ort

import common
from parity import picked

TOLERANCE_S = 0.070
CONSECUTIVE = 4
# Silence on the log-mel: log1p(1000 x) of digital silence is 0; this is far below any music.
SILENT_MEAN = 0.05
SILENT_FRAMES = 25  # 0.5 s


def lock_time(beats, reference, start):
    """Seconds after `start` to the first of CONSECUTIVE beats that all match the reference."""
    beats = [b for b in beats if b >= start]
    hits = [np.min(np.abs(reference - b)) <= TOLERANCE_S if len(reference) else False for b in beats]
    for i in range(len(beats) - CONSECUTIVE + 1):
        if all(hits[i : i + CONSECUTIVE]):
            return beats[i] - start
    return None


def silence_ends(spect):
    """Frames where sound returns after at least SILENT_FRAMES of silence."""
    quiet = spect.mean(1) < SILENT_MEAN
    ends, run = [], 0
    for t, q in enumerate(quiet):
        if q:
            run += 1
        else:
            if run >= SILENT_FRAMES:
                ends.append(t)
            run = 0
    return ends


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("song_a")
    parser.add_argument("song_b")
    parser.add_argument("--a-from", type=float, default=60.0)
    parser.add_argument("--a-seconds", type=float, default=20.0)
    parser.add_argument("--b-from", type=float, default=60.0)
    parser.add_argument("--b-seconds", type=float, default=30.0)
    parser.add_argument("--gap", type=float, default=1.0)
    parser.add_argument("--threads", type=int, default=4)
    args = parser.parse_args()
    sr = common.SAMPLE_RATE
    options = ort.SessionOptions()
    options.intra_op_num_threads = args.threads
    session = ort.InferenceSession(str(common.HERE / "live_zero.onnx"), options, providers=["CPUExecutionProvider"])
    run = lambda window: session.run(None, {"logmel": window})

    a, b = common.resampled(args.song_a), common.resampled(args.song_b)
    cut = lambda x, start, seconds: x[int(start * sr) : int((start + seconds) * sr)]
    song_a = cut(a, args.a_from, args.a_seconds)
    song_b = cut(b, args.b_from, args.b_seconds)
    joined = np.concatenate([song_a, np.zeros(int(args.gap * sr), np.float32), song_b])
    b_start = (len(song_a) + int(args.gap * sr)) / sr

    # Reference: B's stretch with 20 s of B before it.
    lead = 20.0
    warm = cut(b, args.b_from - lead, args.b_seconds + lead)
    ref_beats, _ = picked(*common.stream(run, common.logmel(warm, sr).numpy()))
    reference = ref_beats[ref_beats >= lead] - lead + b_start  # in the joined timeline

    spect = common.logmel(joined, sr).numpy()
    resets = silence_ends(spect)
    print(f"A {args.a_seconds:.0f} s + {args.gap:.1f} s silence + B {args.b_seconds:.0f} s; B starts at {b_start:.2f} s; "
          f"silence ends found at frames {resets} ({[round(r / common.FPS, 2) for r in resets]} s); "
          f"{len(reference)} reference beats in B, the first {reference[0] - b_start:.2f} s after B starts" if len(reference) else "no reference beats in B")
    for label, reset_at in (("window kept", ()), ("window cleared at the silence", resets)):
        beats, _ = picked(*common.stream(run, spect, reset_at=reset_at))
        t = lock_time(beats, reference, b_start)
        print(f"{label}: locked onto B {'never' if t is None else f'{t:.2f} s'} after B starts", flush=True)


if __name__ == "__main__":
    main()
