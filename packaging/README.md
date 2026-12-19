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
