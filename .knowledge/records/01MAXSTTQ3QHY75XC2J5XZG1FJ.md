---
id: "01MAXSTTQ3QHY75XC2J5XZG1FJ"
kind: "invariant"
summary: "with beats, packages carry Dawn as a real file beside the binary, and four projects' licences"
provenance:
  origin: "contemporaneous"
  date: "2026-12-28"
paths:
  - "build.rs"
  - "packaging/Makefile"
  - "packaging/nfpm-beats.yaml"
  - "packaging/check-packages.sh"
  - "packaging/windows-zip.ps1"
  - "docs/licenses/beats"
supersedes: "01MAMDSJ2V23MKCQTBCX4MBJZS"
---

ort-sys links ONNX Runtime statically but Dawn as a shared library, so a beats build does not start without libwebgpu_dawn.so (Linux) or webgpu_dawn.dll plus dxcompiler.dll (Windows). Linux: build.rs gives the binary RUNPATH $ORIGIN/../lib/kinda-mid:$ORIGIN; every package puts the library at <prefix>/lib/kinda-mid/ and depends on libstdc++ >= 13.2. Windows: beside the exe. ort's copy-dylibs leaves the library in target/release as a symbolic link into ~/.cache/ort.pyke.io, and nfpm packs a link as a link: until 2026-12-28 the deb and rpm carried a dangling link to the build machine's cache (found by the owner's review; no release had beats). install and Copy-Item with the link resolved copy the file, so the Makefile gives nfpm a copy in dist/beats. Running a package on the build machine cannot show this, since the link resolves there: packaging/check-packages.sh (make verify, run by CI's beats-linux) requires a regular file of at least 10 MB, no links, and every licence, in the tarball, deb and rpm; beats-windows checks the zip. Licences (docs/licenses/beats, at the exact versions): Beat This! Live Zero (MIT, code and weights; its picker is ported in src/beats/pick.rs), ONNX Runtime with its third-party notices, Dawn, and on Windows the DirectX Shader Compiler. The app also writes Beat This!'s notice beside the model it downloads. Refresh them when ort's ONNX Runtime or the model changes.
