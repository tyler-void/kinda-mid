"""Stage A (2026-12-21): log-mel of three 30 s excerpts from 60 s (shorter.py's), saved for the
WebGPU environment, which has no torch.

    uv run python stage_a_prep.py LIFE_IS_GOOD VICTORY_LAP_FIVE BAN_SHENG_XUE
"""

import pathlib
import sys

import numpy as np

import common  # noqa: E402

OUT = pathlib.Path(__file__).resolve().parent / "results" / "stage_a" / "excerpts"
NAMES = ("life_is_good", "victory_lap_five", "ban_sheng_xue")
SONGS = dict(zip(NAMES, sys.argv[1:4]))
assert len(SONGS) == 3, "give the three songs, in this order: " + ", ".join(NAMES)
OUT.mkdir(parents=True, exist_ok=True)
for name, path in SONGS.items():
    signal = common.resampled(path)
    a = int(60.0 * common.SAMPLE_RATE)
    spect = common.logmel(signal[a : a + int(30.0 * common.SAMPLE_RATE)], common.SAMPLE_RATE).numpy()
    np.save(OUT / f"{name}.npy", spect.astype(np.float32))
    print(name, spect.shape)
