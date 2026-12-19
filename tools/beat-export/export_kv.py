"""Try exporting Live Zero's own KV-cache path (beat_this_live's use_kv_cache=True) to ONNX, and
check whether the result is usable for streaming.

The repo's cache path takes the full window plus 9 (key, value) pairs and returns new ones; its
rotary embedding gets frame_idx as a Python int. The export is traced at one frame, then ONNX and
torch are compared at the next frames: if the offset was frozen into the graph, they diverge.

    uv run python export_kv.py
"""

import numpy as np
import onnx
import onnxruntime as ort
import torch

import common

OUT = common.HERE / "live_zero_kv.onnx"
EXPORT_AT = 300


class Step(torch.nn.Module):
    def __init__(self, inner, frame_idx):
        super().__init__()
        self.inner, self.frame_idx = inner, frame_idx

    def forward(self, window, *past_flat):
        past = [(past_flat[2 * i], past_flat[2 * i + 1]) for i in range(len(past_flat) // 2)]
        out, present = self.inner(window, past_kv=past, use_kv_cache=True, peek_size=1, frame_idx=self.frame_idx)
        return (out["beat"], out["downbeat"], *[t for pair in present for t in pair])


def main():
    torch.manual_seed(0)
    model = common.model()
    common.use_exportable_attention(True)
    spect = torch.rand(EXPORT_AT + 3, common.WINDOW, 128) * 3  # one window per step, warm-up then 3
    past = None
    with torch.inference_mode():
        for i in range(EXPORT_AT):
            _, past = model(spect[i : i + 1], past_kv=past, use_kv_cache=True, peek_size=1, frame_idx=i)
    flat = [t.clone() for pair in past for t in pair]
    names = [f"past_{i // 2}_{'kv'[i % 2]}" for i in range(len(flat))]

    try:
        torch.onnx.export(
            Step(model, EXPORT_AT),
            (spect[EXPORT_AT : EXPORT_AT + 1], *flat),
            str(OUT),
            input_names=["window", *names],
            output_names=["beat", "downbeat", *[n.replace("past", "present") for n in names]],
            opset_version=17,
            dynamo=False,
        )
        onnx.checker.check_model(onnx.load(str(OUT)))
    except Exception as err:  # report, do not hide
        print(f"KV-cache export FAILED: {type(err).__name__}: {str(err).splitlines()[0][:300]}")
        return
    print(f"{OUT.name}: {OUT.stat().st_size / 1e6:.2f} MB, {len(flat)} cache tensors in and out, checker ok")

    session = ort.InferenceSession(str(OUT), providers=["CPUExecutionProvider"])
    onnx_past = [t.numpy() for t in flat]
    torch_past = past
    for step in range(3):
        i = EXPORT_AT + step
        window = spect[i : i + 1]
        with torch.inference_mode():
            ref, torch_past = model(window, past_kv=torch_past, use_kv_cache=True, peek_size=1, frame_idx=i)
        got = session.run(None, {"window": window.numpy(), **dict(zip(names, onnx_past))})
        onnx_past = got[2:]
        diff = max(np.abs(got[0] - ref["beat"].numpy()).max(), np.abs(got[1] - ref["downbeat"].numpy()).max())
        print(f"frame {i} (export traced at {EXPORT_AT}): ONNX vs torch max abs diff {diff:.2e}")


if __name__ == "__main__":
    main()
