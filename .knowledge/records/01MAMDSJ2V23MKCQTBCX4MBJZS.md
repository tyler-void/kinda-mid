---
id: "01MAMDSJ2V23MKCQTBCX4MBJZS"
kind: "invariant"
summary: "with beats, Dawn ships beside the binary: Linux lib/kinda-mid/ via the run path, Windows DLLs by the exe"
provenance:
  origin: "contemporaneous"
  date: "2026-12-24"
paths:
  - "build.rs"
  - "packaging/Makefile"
  - "packaging/nfpm-beats.yaml"
  - "docs/licenses/beats"
---

ort-sys links ONNX Runtime statically but Dawn as a shared library (Dawn cannot be linked statically yet), so a beats build needs libwebgpu_dawn.so (Linux) or webgpu_dawn.dll plus dxcompiler.dll (Windows) at run time; without it the binary does not start ('error while loading shared libraries: libwebgpu_dawn.so'). Linux: build.rs gives bins RUNPATH $ORIGIN/../lib/kinda-mid:$ORIGIN (the second for cargo run from target/, where ort's copy-dylibs links the library beside the binary); every package puts the library at <prefix>/lib/kinda-mid/libwebgpu_dawn.so (tarball lib/kinda-mid/, deb/rpm /usr/lib/kinda-mid/, AUR the same) and depends on libstdc++ >= 13.2. packaging/Makefile detects a beats binary by its NEEDED libwebgpu_dawn.so, refuses one without the run path, takes Dawn into the glibc floor, and generates the beats nfpm config (libstdc++ in both depends lists plus nfpm-beats.yaml). pyke's archives ship no licence files: docs/licenses/beats holds ONNX Runtime v1.31.0's LICENSE and ThirdPartyNotices (which include Dawn's), Dawn's LICENSE at v20260916.214021 (the tag ORT 1.31.0 pins in cmake/deps.txt), and DirectX Shader Compiler 397ffb2's (pinned in Dawn's DEPS; Windows only); every package carrying beat tracking ships the ones for its platform. Refresh them when ort's prebuilt ONNX Runtime version changes.
