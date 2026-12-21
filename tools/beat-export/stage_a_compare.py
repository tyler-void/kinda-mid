"""Each EP's streamed logits against the CPU EP's: max abs difference, and beats/downbeats F
(+-70 ms) of Live Zero's own picks against the CPU EP's picks. Stage A (2026-12-21).

    uv run python stage_a_compare.py
"""

import json
import pathlib

import numpy as np

from parity import picked  # noqa: E402

LOGITS = pathlib.Path(__file__).resolve().parent / "results" / "stage_a" / "logits"
SONGS = ("life_is_good", "victory_lap_five", "ban_sheng_xue")
TOLERANCE_S = 0.070


def f_measure(found, reference):
    if not len(found) or not len(reference):
        return 0.0
    hit = sum(np.min(np.abs(reference - b)) <= TOLERANCE_S for b in found)
    p, r = hit / len(found), hit / len(reference)
    return 2 * p * r / (p + r) if p + r else 0.0


for length in (256, 384, 512):
    ref = np.load(LOGITS / f"cpu_{length}.npz")
    ref_picks = {s: picked(ref[f"{s}_beat"], ref[f"{s}_downbeat"]) for s in SONGS}
    for ep in ("webgpu-dgpu", "webgpu-igpu", "cuda"):
        path = LOGITS / f"{ep}_{length}.npz"
        if not path.exists():
            continue
        got = np.load(path)
        diff = max(float(np.abs(got[k] - ref[k]).max()) for k in ref.files)
        beats, downs = [], []
        for s in SONGS:
            b, d = picked(got[f"{s}_beat"], got[f"{s}_downbeat"])
            beats.append(round(f_measure(b, ref_picks[s][0]), 3))
            downs.append(round(f_measure(d, ref_picks[s][1]), 3))
        print(json.dumps({"ep": ep, "length": length, "max_abs_logit_diff": diff,
                          "beats_F": beats, "downbeats_F": downs}), flush=True)
