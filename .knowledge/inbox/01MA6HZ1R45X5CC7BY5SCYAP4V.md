---
id: "01MA6HZ1R45X5CC7BY5SCYAP4V"
kind: "decision"
summary: "releases: a v* tag builds Linux (tar.xz, deb, rpm) and a Windows zip, then updates the AUR's kinda-mid, -bin and -git"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - ".github/workflows/release.yml"
  - ".github/workflows/ci.yml"
  - "packaging/aur/"
  - "packaging/nfpm.yaml"
  - "src/main.rs"
rejected:
  - "an MSI or other Windows installer: a zip with the exe runs without one, and an installer needs signing to avoid SmartScreen warnings anyway"
  - "cross-compiling Windows from Linux: the msvc target needs the Windows SDK to link; a windows-2025 runner builds and also runs the tests"
  - "pushing to the AUR from a laptop by hand: easy to forget pkgrel or the .SRCINFO; the job derives both from the tag"
---

Owner's request, 2026-12-19. `release.yml` on a `v<version>` or `v<version>-<n>` tag:
1. `build-and-package` (Ubuntu 24.04 container, glibc 2.39 floor) validates the tag against Cargo.toml and main, lints, tests, and builds the tarball, .deb and .rpm (nFPM; its metadata now names this project and maintainer, not OpenMeters').
2. `build-windows` (windows-2025) lints, tests and builds `kinda-mid-<version>-x86_64-pc-windows-msvc.zip` (exe, README, LICENSE, licenses/). Release builds use the GUI subsystem (`windows_subsystem` in main.rs), so no console window opens.
3. `publish` checks the Linux sums, writes one SHA256SUMS over all five assets and creates the release.
4. `aur` (archlinux:base-devel) sets pkgver, pkgrel (package release + 1) and `_tag` in `packaging/aur/kinda-mid` (builds from the tag's source archive) and `kinda-mid-bin` (the release tarball), fills sha256sums with updpkgsums, regenerates .SRCINFO, runs namcap, verifies the source package's download and test-builds -bin. Only when the `AUR_SSH_PRIVATE_KEY` secret is set does it push the three to the AUR, over SSH with the host keys pinned to the fingerprints the AUR publishes; `kinda-mid-git` is pushed only when its PKGBUILD changes. The three conflict with each other and provide `kinda-mid`.

`ci.yml` gained a windows-2025 job (clippy and tests), since nothing else compiles the WASAPI backend before a release.

Depends come from the binary: it links glibc, libgcc and libpipewire, and loads Wayland, X11/xcb, xkbcommon, Vulkan and EGL at runtime.

Not yet verified (2026-12-19): no workflow has run. GitHub Actions showed "not currently enabled" on the repo even though the API reports `enabled: true`; the Actions tab needs its "Enable Actions on this repository" button. The Windows build passes clippy cross-checked from Linux; linking and its tests are unproven until CI runs.
