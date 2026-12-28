"""Reference logits for the model as the app runs it (live_zero_256.onnx, CPU EP) on the committed
fixture's log-mel: 256-frame windows every 8 frames (`*_256_hop8.f32`, the Rust parity test), and
one pass over the first 253 frames (`selfcheck_256.f32`, beat then downbeat logits, which the app
compares its GPU with when it starts).

    uv run python fixture_live.py
"""

import numpy as np
import onnxruntime as ort

import common
from alignment import WINDOW, live

FIXTURE = common.HERE / "fixture"


def main():
    options = ort.SessionOptions()
    options.intra_op_num_threads = 4
    model = str(common.HERE / "live_zero_256.onnx")
    session = ort.InferenceSession(model, options, providers=["CPUExecutionProvider"])
    spect = np.fromfile(FIXTURE / "logmel_512x128.f32", "<f4").reshape(512, 128)
    beat, downbeat = live(session, spect)
    beat.astype("<f4").tofile(FIXTURE / "beat_256_hop8.f32")
    downbeat.astype("<f4").tofile(FIXTURE / "downbeat_256_hop8.f32")
    real = WINDOW - common.TOLERANCE
    window = np.zeros((1, WINDOW, 128), np.float32)
    window[0, :real] = spect[:real]
    b, d = session.run(None, {"logmel": window})
    np.concatenate([b[0, :real], d[0, :real]]).astype("<f4").tofile(FIXTURE / "selfcheck_256.f32")
    print(f"{real} frames, logits {b.min():.1f}..{b.max():.1f}, {d.min():.1f}..{d.max():.1f}")


if __name__ == "__main__":
    main()
