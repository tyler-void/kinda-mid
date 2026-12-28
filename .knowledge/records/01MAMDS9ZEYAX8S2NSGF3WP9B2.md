---
id: "01MAMDS9ZEYAX8S2NSGF3WP9B2"
kind: "gotcha"
summary: "a restored ort.pyke.io cache skips ort-sys's hash check: it verifies only when it downloads"
provenance:
  origin: "contemporaneous"
  date: "2026-12-24"
paths:
  - "Cargo.toml"
  - "packaging"
---

ort-sys 2.0.0-rc.15 (build/main.rs) extracts pyke's prebuilt archive to <cache>/ort.pyke.io/dfbin/<target>/<archive sha256> (Linux $XDG_CACHE_HOME or ~/.cache; Windows %LOCALAPPDATA%) and checks the archive against the sha256 pinned in its build/download/dist.tsv while it downloads (Linux webgpu 28903773...f959, Windows webgpu e52287a4...9b66). If that directory already exists it is used as is, unchecked. So a CI cache of that directory (or anything that pre-fills it) must check the extracted files itself; the directory's name alone proves nothing. Setting ORT_LIB_PATH links from another directory and also skips the download. Sizes to plan the cache around: Linux 148 MB (libonnxruntime.a 136 MB, libwebgpu_dawn.so 12 MB), Windows about 1.04 GB (onnxruntime.lib 1.0 GB, dxcompiler.dll 16.8 MB, webgpu_dawn.dll 6.5 MB).
