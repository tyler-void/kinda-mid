# Packaging

Mostly everything needed to produce distribution packages for
kinda-mid is contained within this directory.

Windows gets a zip (`kinda-mid-<version>-x86_64-pc-windows-msvc.zip`) built by the
release workflow. Arch users get the AUR packages in [`aur/`](aur/): `kinda-mid`
(built from the release's source), `kinda-mid-bin` (the release tarball) and
`kinda-mid-git` (`main`); the release workflow updates and publishes them.

## Requirements

- `cargo` (to produce the release binary, invoked separately)
- [`nfpm`](https://nfpm.goreleaser.com/)
- `git`, `rustc`, `objdump`, `tar`, `xz`, `sha256sum`, `awk`

## Files

- `Makefile` - driver.
- `nfpm.yaml` - deb/rpm spec.
- `copyright` - Debian copyright/license metadata, also shipped in
  tarballs.

## Building

**Build the release binary first from the repo root.** The Makefile
only assembles artifacts.

```bash
cargo build --locked --release # from repo root
cd packaging

make check        # print the package ABI/dependency floor
make MAX_GLIBC_VERSION=2.39 check
make tarball      # dist/kinda-mid-<version>-x86_64-linux-gnu.tar.xz
make deb          # dist/kinda-mid_<version>-0_amd64.deb
make rpm          # dist/kinda-mid-<version>-0.x86_64.rpm
make RELEASE=1 all # rebuild example
make all          # all of the above, plus SHA256SUMS
make clean        # wipe dist/
```

Version comes from the root `Cargo.toml`; `RELEASE` defaults to `0`.
See [release tags](../CONTRIBUTING.md#release-tags) for rebuild
numbering.

Run nFPM through `make`. `MAX_GLIBC_VERSION` is optional for local
builds, but CI sets it so official artifacts cannot move to a newer
glibc floor.

## Artifact paths (example version)

```
dist/
  kinda-mid-<version>-x86_64-linux-gnu/      staging tree for the tarball
  kinda-mid-<version>-x86_64-linux-gnu.tar.xz
  kinda-mid_<version>-<release>_amd64.deb
  kinda-mid-<version>-<release>.x86_64.rpm
  SHA256SUMS
```

`dist/` is gitignored.

## Runtime dependencies

- `glibc` >= 2.39 for pre-built release artifacts. Local packages
  declare the highest `GLIBC_*` symbol required by the built binary.
- `libgcc_s.so.1`
- `libpipewire-0.3.so.0` >= 0.3.77 (audio capture and graph
  integration)
- Graphics: `libvulkan.so.1` plus a Vulkan ICD, or `libEGL.so.1` plus
  a compatible OpenGL driver. Debian/RPM packages depend on both
  loaders; Mesa's EGL and software drivers provide the llvmpipe CPU
  fallback.
- Wayland: `libwayland-client.so.0`, plus `libwayland-egl.so.1` for
  OpenGL.
- X11: `libX11.so.6`, `libX11-xcb.so.1`, `libxcb.so.1`,
  `libXcursor.so.1`, `libXi.so.6`
- Keyboard input: `libxkbcommon.so.0`, `libxkbcommon-x11.so.0`

Some graphics/windowing libraries are loaded with `dlopen`, so they
may not appear in `readelf -d` output.

## Tarball layout

```
kinda-mid-<version>-x86_64-linux-gnu/
  bin/kinda-mid
  share/applications/kinda-mid.desktop
  share/icons/hicolor/scalable/apps/kinda-mid.svg
  share/doc/kinda-mid/copyright
  share/licenses/kinda-mid/LICENSE
  share/licenses/kinda-mid/iced_widget_pane_grid.md
  LICENSE
  README.md
```

## Beat tracking (Cargo feature `beats`)

Beat tracking runs a small model on ONNX Runtime's WebGPU execution provider, from pyke's
prebuilt ONNX Runtime 1.31 that ort-sys downloads at build time. It roughly triples the
download, so it is a Cargo feature, off in a plain `cargo build`; **release builds enable it, from
0.3.0** (measurements: `tools/beat-export/README.md`). The AUR recipes that build from source do
not: ort-sys would download during `build()`. The model itself (9 MB) is in no package: the app downloads it
the first time Beats is turned on, checks its sha256, and keeps it in the user's data folder.

| Release profile | without `beats` | with `beats` |
|---|---|---|
| Linux binary | 15.1 MB | 45.5 MB, plus `libwebgpu_dawn.so` 12.4 MB |
| Linux `.tar.xz` (xz -9) | 4.4 MB | 14.3 MB |
| Windows exe | 11.1 MB | 32.0 MB, plus `webgpu_dawn.dll` 6.5 MB and `dxcompiler.dll` 16.8 MB |
| Windows zip | 4.8 MB | 23.0 MB |

ONNX Runtime is linked statically. Dawn (WebGPU) is a shared library and has to ship with the
binary, or the binary does not start:

- **Linux:** `build.rs` gives the binary the run path `$ORIGIN/../lib/kinda-mid` (and `$ORIGIN`,
  for `cargo run`). The Makefile notices a binary that needs `libwebgpu_dawn.so` and ships it in
  `lib/kinda-mid/` (tarball) or `/usr/lib/kinda-mid/` (deb, rpm), adds `libstdc++ >= 13.2`
  (`GLIBCXX_3.4.32`) to the deb and rpm dependencies through a generated config
  (`nfpm.yaml` plus `nfpm-beats.yaml`), and counts Dawn in the glibc floor (it needs 2.38). The
  AUR packages install it in `/usr/lib/kinda-mid/` when the build has it.
- **Windows:** `windows-zip.ps1` puts `webgpu_dawn.dll` and `dxcompiler.dll` beside the exe.
  `DirectML.dll` comes from Windows itself.
- **Licences:** pyke's archives carry none, so `docs/licenses/beats/` has Beat This!'s (the
  model's), ONNX Runtime's, Dawn's and the DirectX Shader Compiler's at the exact versions, and every package carrying
  beat tracking ships them (`docs/licenses/beats/README.md`).

`kinda-mid --beats-check [MODEL]` checks a built or packaged binary: it prints ONNX Runtime's
build info and, given the model, opens a WebGPU session and runs the app's self-check on it (exit
0 if it worked, 1 if not, 2 in a build without beat tracking).

**Downloaded binaries.** ort-sys checks pyke's archive against the sha256 it pins, but only when
it downloads; a cache it finds already unpacked (`~/.cache/ort.pyke.io/dfbin/<target>/<archive
sha256>`, Windows `%LOCALAPPDATA%\ort.pyke.io\...`) it uses unchecked. CI caches that directory,
so `check-ort-binaries.sh TARGET` checks every unpacked file against `ort-binaries.sha256` after
each build. CI's `beats-linux` and `beats-windows` jobs build the release with `beats`, check
the files, package it as a release would, and run `--beats-check` on the packaged binary.

```bash
cargo build --locked --release --features beats    # from the repo root
packaging/check-ort-binaries.sh x86_64-unknown-linux-gnu
make -C packaging all                              # ships Dawn because the binary needs it
make -C packaging verify                           # Dawn a real file and every licence, in all three
```
