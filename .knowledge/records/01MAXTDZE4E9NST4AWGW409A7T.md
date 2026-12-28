---
id: "01MAXTDZE4E9NST4AWGW409A7T"
kind: "decision"
summary: "releases ship beat tracking from 0.3.0; the Cargo feature beats stays off in a plain build"
provenance:
  origin: "contemporaneous"
  date: "2026-12-28"
paths:
  - "Cargo.toml"
  - ".github/workflows/release.yml"
  - "packaging"
  - "src/beats.rs"
supersedes: "01MAMDS9WTN410T9W6WGS845KF"
rejected:
  - "two downloads, with and without beats: twice the assets to test and choose between"
  - "beats on in every build: triples a source build's download, and makes AUR builds fetch during build()"
  - "loading Microsoft's plugin EP at run time: the owner chose pyke's build through ort"
---

2026-12-28, the owner: release the beat tracker as 0.3. ort (2.0.0-rc.15, pyke's ONNX Runtime 1.31 WebGPU build) roughly triples the download: Linux binary 15.1 -> 45.5 MB plus libwebgpu_dawn.so 12.4 MB (tar.xz 4.4 -> 14.3 MB), Windows zip 4.8 -> 23.0 MB, measured 2026-12-24. So it is an optional dependency behind feature beats, off for cargo build and for the AUR recipes that build from source (ort-sys would download during build()), and on in release.yml for the tarball, deb, rpm and Windows zip (and so kinda-mid-bin). Beats itself is a setting, off by default; the model (9 MB) is downloaded only when it is turned on. release.yml checks pyke's files against packaging/ort-binaries.sha256, and looks inside the packages (make verify) before publishing. New runtime need: libstdc++ >= 13.2; the glibc floor stays 2.39. kinda-mid --beats-check [MODEL] tells whether a binary finds its libraries and, given the model, passes the self-check (exit 0, 1, or 2 without the feature).
