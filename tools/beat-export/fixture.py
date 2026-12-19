"""The reference fixture for kinda-mid's Rust parity tests (Phase 1): 512 frames (10.24 s) of the
README demo track, an original drumstep piece generated for kinda-mid with ACE-Step 1.5 (MIT; its
output free to use), with the log-mel features and the logits of one live_zero.onnx pass.

Everything is raw little-endian float32, so the Rust test needs no new crate; meta.json says what
each file is. Committed in fixture/.

    uv run python fixture.py TRACK.flac [--from 25]
"""

import argparse
import hashlib
import json

import numpy as np
import onnxruntime as ort
import torch

import common

OUT = common.HERE / "fixture"
HOP = 441


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("track")
    parser.add_argument("--from", dest="start", type=float, default=25.0)
    args = parser.parse_args()
    OUT.mkdir(exist_ok=True)

    signal = common.resampled(args.track)
    # A centred STFT gives 1 + N // hop frames: exactly one window from (WINDOW - 1) hops.
    first = int(round(args.start * common.SAMPLE_RATE))
    audio = signal[first : first + (common.WINDOW - 1) * HOP]
    spect = common.logmel(audio, common.SAMPLE_RATE)
    assert spect.shape == (common.WINDOW, 128), spect.shape

    session = ort.InferenceSession(str(common.HERE / "live_zero.onnx"), providers=["CPUExecutionProvider"])
    beat, downbeat = session.run(None, {"logmel": spect.numpy()[None]})
    common.use_exportable_attention(False)
    with torch.inference_mode():
        ref = common.model()(spect[None])
    torch_beat, torch_downbeat = ref["beat"][0].numpy(), ref["downbeat"][0].numpy()

    files = {
        "audio_22050.f32": audio.astype("<f4"),
        "logmel_512x128.f32": spect.numpy().astype("<f4"),
        "beat_onnx.f32": beat[0].astype("<f4"),
        "downbeat_onnx.f32": downbeat[0].astype("<f4"),
        "beat_torch.f32": torch_beat.astype("<f4"),
        "downbeat_torch.f32": torch_downbeat.astype("<f4"),
    }
    for name, data in files.items():
        (OUT / name).write_bytes(data.tobytes())
    sha = lambda path: hashlib.sha256(path.read_bytes()).hexdigest()
    meta = {
        "source": {
            "track": "kinda-mid's README demo track (take dark-3310), an original drumstep piece generated "
                     "with ACE-Step 1.5 (https://github.com/ACE-Music/ACE-Step-1.5, MIT; output free to use)",
            "from_seconds": args.start,
            "original_rate": "48000 Hz stereo FLAC, mixed to mono and resampled with soxr (HQ) to 22050 Hz",
        },
        "files": {
            "audio_22050.f32": f"mono float32 LE, 22050 Hz, {len(audio)} samples ((512 - 1) * 441)",
            "logmel_512x128.f32": "float32 LE, row-major [frame][mel], 512 x 128",
            "beat_onnx.f32": "beat logits from one live_zero.onnx pass over the whole window, 512",
            "downbeat_onnx.f32": "downbeat logits, same pass, 512",
            "beat_torch.f32": "beat logits from the published model in torch (flex_attention), 512",
            "downbeat_torch.f32": "downbeat logits, same, 512",
        },
        "preprocessing": {
            "transform": "torchaudio.transforms.MelSpectrogram",
            "sample_rate": 22050, "n_fft": 1024, "win_length": 1024, "window": "hann (periodic)",
            "hop_length": HOP, "center": True, "pad_mode": "reflect",
            "f_min": 30, "f_max": 11000, "n_mels": 128, "mel_scale": "slaney", "norm": None,
            "normalized": "frame_length", "power": 1,
            "log": "log1p(1000 * mel)", "output": "[frames, 128], frames = 1 + samples // 441, 50 fps",
        },
        "model": {
            "name": "Beat This! Live Zero (CPJKU/beat_this_live @ 353065f, MIT)",
            "checkpoint_sha256": sha(common.CHECKPOINT),
            "onnx_sha256": sha(common.HERE / "live_zero.onnx"),
            "input": "logmel [1, 512, 128] float32", "outputs": "beat, downbeat [1, 512] float32 logits",
        },
        "max_abs_diff_onnx_vs_torch": {
            "beat": float(np.abs(beat[0] - torch_beat).max()),
            "downbeat": float(np.abs(downbeat[0] - torch_downbeat).max()),
        },
    }
    (OUT / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    print(json.dumps(meta["max_abs_diff_onnx_vs_torch"]), {n: (OUT / n).stat().st_size for n in files})


if __name__ == "__main__":
    main()
