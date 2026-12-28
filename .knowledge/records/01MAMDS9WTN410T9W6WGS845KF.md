---
id: "01MAMDS9WTN410T9W6WGS845KF"
kind: "decision"
summary: "beat tracking is the Cargo feature beats, off by default: ort with pyke's 1.31 WebGPU build triples the download"
provenance:
  origin: "contemporaneous"
  date: "2026-12-24"
paths:
  - "Cargo.toml"
  - "build.rs"
  - "src/beats.rs"
  - "src/lib.rs"
  - "src/main.rs"
  - "packaging/Makefile"
  - "packaging/nfpm-beats.yaml"
rejected:
  - "beat tracking always built in: triples the Linux download and nearly quintuples the Windows zip for every user"
  - "loading Microsoft's plugin EP at run time (Stage A's path): the owner chose pyke's 1.31 build through ort's webgpu feature"
---

2026-12-24, before Stage B step 2, by the owner's rule (measure the release with and without beat tracking; if large, make it a feature). Measured with ort 2.0.0-rc.15 (features std, webgpu, download-binaries, tls-rustls, copy-dylibs, api-31) and a probe that reaches a WebGPU session, release profile (fat LTO, stripped). Linux: binary 15.1 -> 45.5 MB plus libwebgpu_dawn.so 12.4 MB; xz -9 4.4 -> 14.3 MB; new runtime needs libstdc++ (GLIBCXX_3.4.32, GCC 13.2+) and Dawn; glibc stays within the release's 2.39 cap (Dawn needs 2.38). Windows (CI, windows-2025): exe 11.1 -> 32.0 MB plus webgpu_dawn.dll 6.5 MB and dxcompiler.dll 16.8 MB; zip 4.8 -> 23.0 MB; DirectML.dll comes from Windows, no D3D12Core.dll needed. pyke's static onnxruntime is 136 MB (.a) on Linux and 1.0 GB (.lib) on Windows. So ort is an optional dependency behind feature beats, off by default; kinda-mid --beats-check [MODEL] (src/beats.rs) prints ORT's build info and, given a model, opens a WebGPU session with error_on_failure, exit 0/1, 2 without the feature; packaging uses it to prove a packaged binary finds its libraries. Verified locally: ORT reports rel-1.31.0 commit 402979a and a WebGPU session on live_zero_256.onnx.
