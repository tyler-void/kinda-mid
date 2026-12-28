"""Where Live Zero's peaks fall against the beats: synthetic drum patterns whose hits are at known
times (five tempos, off the 20 ms frame grid), run as the app runs the model (256 frames, hop 8),
each pick from parity.py's `picked` (the peak's own frame) compared with the hit it belongs to.

    uv run python alignment.py
"""

import numpy as np
import onnxruntime as ort

import common
from parity import picked

SR = common.SAMPLE_RATE
WINDOW, HOP = 256, 8


def drums(bpm, start, seconds, seed):
    rng = np.random.default_rng(seed)
    out = np.zeros(int(seconds * SR) + SR, np.float32)
    beats = np.arange(start, seconds - 0.5, 60 / bpm)
    t = np.arange(int(0.18 * SR)) / SR

    def add(at, sound):
        n = int(round(at * SR))
        out[n : n + len(sound)] += sound.astype(np.float32)

    for i, at in enumerate(beats):
        phase = 2 * np.pi * (50 * t + 2 * (1 - np.exp(-30 * t)))
        add(at, np.sin(phase) * np.exp(-18 * t) * (0.9 if i % 4 == 0 else 0.6))
        if i % 2:
            add(at, rng.normal(size=len(t)) * np.exp(-30 * t) * 0.4)
        add(at + 30 / bpm, rng.normal(size=900) * np.exp(-np.arange(900) / 200) * 0.12)
    return out, beats


def live(session, spect):
    """hop.py's stream_hop with a 256-frame window."""
    real = WINDOW - common.TOLERANCE
    window = np.zeros((1, WINDOW, spect.shape[1]), np.float32)
    beat, downbeat = np.empty(len(spect), np.float32), np.empty(len(spect), np.float32)
    for t in range(0, len(spect), HOP):
        new = spect[t : t + HOP]
        n = len(new)
        window[0, : real - n] = window[0, n:real]
        window[0, real - n : real] = new
        b, d = session.run(None, {"logmel": window})
        beat[t : t + n], downbeat[t : t + n] = b[0, real - n : real], d[0, real - n : real]
    return beat, downbeat


def main():
    options = ort.SessionOptions()
    options.intra_op_num_threads = 4
    model = str(common.HERE / "live_zero_256.onnx")
    session = ort.InferenceSession(model, options, providers=["CPUExecutionProvider"])
    every = []
    for seed, (bpm, start) in enumerate([(87, 0.413), (103, 0.507), (120, 0.691), (128, 0.333), (143, 0.571)]):
        audio, beats = drums(bpm, start, 30, seed)
        found, _ = picked(*live(session, common.logmel(audio, SR).numpy()))
        found = found[(found > 6) & (found < 29)]
        error = np.array([(p - beats[np.argmin(np.abs(beats - p))]) * 1000 for p in found])
        on_beat = error[np.abs(error) < 100]
        every.extend(on_beat)
        print(f"{bpm} BPM: {len(on_beat)} of {len(found)} picks on a beat, pick minus hit: "
              f"mean {on_beat.mean():.1f} ms, sd {on_beat.std():.1f}")
    print(f"all: mean {np.mean(every):.1f} ms, median {np.median(every):.1f}, sd {np.std(every):.1f}")


if __name__ == "__main__":
    main()
