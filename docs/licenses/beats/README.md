# Licences for beat tracking (Cargo feature `beats`)

A build with beat tracking carries code from these projects. pyke's prebuilt archives that ort-sys
downloads ship no licence files, so these are taken from upstream at the exact versions the build
uses, and every package and archive that carries beat tracking ships them.

| File | Project and version | Where it is in the build |
|---|---|---|
| `beat_this_live-LICENSE.txt` (MIT, code and weights) | Beat This! Live Zero, `github.com/CPJKU/beat_this_live` at `353065f` | the model the app downloads (release `beats-model-1`), and the peak picking ported in `src/beats/pick.rs`; the app writes it beside the model too |
| `onnxruntime-LICENSE.txt` (MIT) | ONNX Runtime v1.31.0 (commit 402979a, as `--beats-check` reports) | linked statically into the binary |
| `onnxruntime-ThirdPartyNotices.txt` | the same; it includes Dawn's BSD licence and the libraries ONNX Runtime builds in | linked statically |
| `dawn-LICENSE.txt` (BSD-3-Clause and others, by path) | Dawn v20260916.214021, the tag ONNX Runtime 1.31.0 pins in `cmake/deps.txt` | `libwebgpu_dawn.so` / `webgpu_dawn.dll` beside the binary |
| `dxcompiler-LICENSE.txt` (University of Illinois/NCSA and others) | DirectX Shader Compiler 397ffb2, the revision Dawn's tag pins in `DEPS` | `dxcompiler.dll` beside the exe (Windows only) |
| `dxcompiler-ThirdPartyNotices.txt` | the same | Windows only |

Sources: `github.com/microsoft/onnxruntime` at `v1.31.0`, `github.com/google/dawn` at
`v20260916.214021`, `github.com/microsoft/DirectXShaderCompiler` at `397ffb2264b4650c97b2418ec9a0f07228719317`.
When ort or its prebuilt ONNX Runtime version changes, refresh them from the new versions.
