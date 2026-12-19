"""Export Beat This! Live Zero to ONNX without the KV cache: log-mel [1, 512, 128] at 50 fps in,
beat and downbeat logits [1, 512] out. Checks first that the exportable attention matches the
original flex_attention path, then that ONNX Runtime matches torch.

    uv run python export.py            # writes live_zero.onnx
"""

import numpy as np
import onnx
import onnxruntime as ort
import torch

import common

OUT = common.HERE / "live_zero.onnx"


def main():
    torch.manual_seed(0)
    model = common.model()
    x = torch.randn(1, common.WINDOW, 128).abs() * 3  # log-mel-like: non-negative, a few units

    with torch.inference_mode():
        common.use_exportable_attention(False)
        flex = model(x)
        common.use_exportable_attention(True)
        sdpa = model(x)
    for key in ("beat", "downbeat"):
        diff = (flex[key] - sdpa[key]).abs().max().item()
        print(f"torch, flex_attention vs masked SDPA, {key}: max abs diff {diff:.2e}")
        assert diff < 1e-4, "the exportable attention does not match the original"

    torch.onnx.export(
        common.Logits(model),
        (x,),
        str(OUT),
        input_names=["logmel"],
        output_names=["beat", "downbeat"],
        opset_version=17,
        dynamo=False,
    )
    onnx.checker.check_model(onnx.load(str(OUT)))
    size = OUT.stat().st_size
    print(f"{OUT.name}: {size / 1e6:.2f} MB, opset 17, checker ok")

    session = ort.InferenceSession(str(OUT), providers=["CPUExecutionProvider"])
    beat, downbeat = session.run(None, {"logmel": x.numpy()})
    for key, got in (("beat", beat), ("downbeat", downbeat)):
        diff = np.abs(got - flex[key].numpy()).max()
        print(f"ONNX Runtime vs torch (flex), {key}: max abs diff {diff:.2e}")


if __name__ == "__main__":
    main()
