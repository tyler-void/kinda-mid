# kinda-mid

Audio meters for Linux that move with the music. A spectrum that looks and
moves like Easy Effects', an oscilloscope and a stereometer, in one window over
a lava lamp that the music plays.

kinda-mid began as a fork of [OpenMeters](https://github.com/httpsworldview/openmeters)
by Maika Namuo, and keeps all of its meters (spectrum, spectrogram, oscilloscope,
waveform, stereometer, loudness). It took a different taste, so it took a
different name. See [Credits](#credits).

## What it adds

- **Smooth spectrum** modelled on Easy Effects 8.3.3: log-spaced power bands
  (100 by default, 20 Hz - 20 kHz), drawn as a spline, with an automatic level
  range that follows the music.
- **Stacked layout**: the spectrum across the top, the other meters beneath it,
  and no walls between them. The spectrum's dips sink past its floor, its glow
  and grid fade out, and the oscilloscope's trace dissolves at its ends.
- **Lit backdrops** behind the meters, one layer per part of the music. Every
  layer moves on its own clock; the music only changes how big, bright or bent
  it is.
  - *Bass*: soft drifting lights (**Halo**) or metaball wax that swells and
    merges on the beat (**Lava lamp**).
  - *Mids*: eight taut strings, each a small spectrum of its own slice of the
    mids, that leap and spring back.
  - *Treble*: colourful motes that rise, fade in and twinkle.
- **Theme options**: a spectrum line colour (`spectrum_line`), and a line width
  for the spectrum and the oscilloscope.

Every new option defaults to the original behaviour, so an OpenMeters
configuration looks the same until you change it.

## Installation

### Prerequisites

1. A graphical Linux session on X11 or Wayland.
2. PipeWire 0.3.77 or newer, installed and running.
3. A Vulkan or OpenGL/EGL driver stack. **Vulkan is recommended.**

Bar mode additionally requires a Wayland compositor that exposes
`zwlr_layer_shell_v1`.

### Build from source

Install a Rust toolchain with [rustup](https://rustup.rs/) (the version in
`Cargo.toml`'s `rust-version`), plus `clang`, `pkgconf` and the PipeWire headers.

```bash
git clone https://github.com/tyler-void/kinda-mid
cd kinda-mid
cargo build --release
./target/release/kinda-mid
```

On Arch, a PKGBUILD lives in the author's dotfiles
(`btw-arch-dots/pkgbuilds/kinda-mid`).

## Configuration

Settings live in `$XDG_CONFIG_HOME/kinda-mid/` (default `~/.config/kinda-mid/`)
as `settings.json` and `themes/*.json`. Both can be edited by hand and reload
while kinda-mid runs. On the first start, an existing `~/.config/openmeters/` is
copied over; the original is left alone.

Useful keys:

- `main_window.layout`: `row` or `stacked`; `main_window.spectrum_share`: the
  spectrum's share of the height in percent (20-85).
- `main_window.backdrop`: `plain`, `halo` or `lava`.
- `visuals.width_basis`: pixel-scale weights for the panes in a row; each is
  floored at its meter's minimum width, so use values like 1150 and 570, not 3
  and 1.
- Spectrum: `display_mode: smooth`, `smooth_points`, `min_frequency`,
  `max_frequency`, `auto_range`, `auto_range_span_db`, `line_width`.
- Theme: `spectrum_line` (for example `"#F5C2E7"`).

Values outside the GUI's ranges are accepted; unknown keys are logged and
dropped. To reset, delete `settings.json` while kinda-mid is closed.

### Forcing a renderer

```bash
WGPU_BACKEND=gl kinda-mid                        # OpenGL
WGPU_BACKEND=vulkan kinda-mid                    # Vulkan
LIBGL_ALWAYS_SOFTWARE=1 WGPU_BACKEND=gl kinda-mid # Mesa llvmpipe
```

## Credits

**kinda-mid is built on [OpenMeters](https://github.com/httpsworldview/openmeters)
by Maika Namuo**: its audio capture, analysis, meters and interface are
OpenMeters' work, and its source files keep their original copyright notices.
If you like the meters themselves, go star OpenMeters.

The backdrop's lights, grain and colours come from the author's own
[daily-drip](https://github.com/tyler-void) design, and the Smooth spectrum
follows [Easy Effects](https://github.com/wwmm/easyeffects).

OpenMeters' own credits, which kinda-mid inherits:

### Projects

- **MiniMeters** (<https://minimeters.app/>) inspired this project. If
  you can, please support their work.
- **Corrscope** (<https://github.com/corrscope/corrscope>) was a key
  reference for correlation-triggered oscilloscope stability.
- **EasyEffects** (<https://github.com/wwmm/easyeffects>) has been a
  valuable reference for PipeWire integration and audio processing.
- **Ardura's Scrolloscope** (<https://github.com/ardura/Scrollscope>)
- **Tim Strasser's Oszilloskop**
  (<https://github.com/timstr/oszilloskop>)
- **Audacity** (<https://www.audacityteam.org/>)
- **FFmpeg** (<https://ffmpeg.org/>)
- **libebur128** (<https://github.com/jiixyj/libebur128>), the
  original C library for EBU R 128 loudness measurement.
- **Brecht De Man's companion Python implementation** (see referenced
  paper below) (<https://github.com/BrechtDeMan/loudness.py>)
- **BBC's audiowaveform** (<https://github.com/bbc/audiowaveform>)
- **librosa** (<https://librosa.org/>)

### Papers and Standards

- [ITU-R
  BS.1770-5](https://www.itu.int/dms_pubrec/itu-r/rec/bs/R-REC-BS.1770-5-202311-I!!PDF-E.pdf),
  loudness and true peak measurement.
- [EBU Tech 3341](https://tech.ebu.ch/docs/tech/tech3341.pdf), 'EBU
  Mode' loudness metering.
- [EBU Tech 3342](https://tech.ebu.ch/docs/tech/tech3342.pdf),
  loudness range measurement.
- [IEC 61672-1](https://webstore.iec.ch/en/publication/5708),
  A-weighting reference curve.
- Brecht De Man, "[Evaluation of Implementations of the EBU R128
  Loudness
  Measurement](https://aes2.org/publications/elibrary-page/?id=19790)",
  145th Audio Engineering Society Convention, paper 10064, October
  2018.
- A. de Cheveigné and H. Kawahara, "[YIN, a fundamental frequency
  estimator for speech and
  music](https://web.archive.org/web/20201112014247/http://audition.ens.fr/adc/pdf/2002_JASA_YIN.pdf)",
  Journal of the Acoustical Society of America, vol. 111, no. 4, April
  2002.
  - Historically, the algorithm within this paper was implemented by
    our oscilloscope.
- F. Auger and P. Flandrin, "[Improving the readability of
  time-frequency and time-scale representations by the reassignment
  method](https://perso.ens-lyon.fr/patrick.flandrin/IEEE_SP1995.pdf)",
  IEEE Transactions on Signal Processing, vol. 43, no. 5, May 1995.
- K. Kodera, R. Gendrin, and C. de Villedary, "[Analysis of
  time-varying signals with small BT
  values](https://doi.org/10.1109/TASSP.1978.1163047)", IEEE
  Transactions on Acoustics, Speech, and Signal Processing, vol. 26,
  no. 1, February 1978.
- S. Fulop and K. Fitz, "[Algorithms for computing the time-corrected
  instantaneous frequency (reassigned) spectrogram, with
  applications](https://doi.org/10.1121/1.2133000)", Journal of the
  Acoustical Society of America, vol. 119, no. 1, January 2006.
- K. Fitz and S. Fulop, "[A Unified Theory of Time-Frequency
  Reassignment](https://arxiv.org/pdf/0903.3080)", arXiv:0903.3080,
  March 2009.

### Libraries

- **iced_exwlshell** and related crates
  (<https://github.com/waycrate/exwlshelleventloop>)
  - Special thanks to Decodetalkers for reviewing and merging my
    patches, and for maintaining such a useful library.
- **Iced** (<https://github.com/iced-rs/iced>)
- **RustFFT** (<https://github.com/ejmahler/RustFFT>)
- **RealFFT** (<https://github.com/HEnquist/realfft>)
- **wgpu** (<https://github.com/gfx-rs/wgpu>)

## License

kinda-mid is licensed under the GNU General Public License v3.0 or later, like
OpenMeters before it; see [LICENSE](LICENSE). Copyright (C) 2026 Maika Namuo
(OpenMeters) and 2026 Tyler (kinda-mid's changes).
