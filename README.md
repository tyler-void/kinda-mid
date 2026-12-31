# kinda-mid

**Audio meters for Linux and Windows that move with the music.**

![kinda-mid: a glass vessel turned on a lathe from a real spectrum, with lava-lamp wax in peach, pink, mauve and teal inside, a frequency scale from 20 Hz to 20 kHz engraved beside it with the mids marked, and the words kinda-mid, audio meters that move with the music](https://github.com/user-attachments/assets/12d1d76c-641a-430e-aa4f-92253ce012bf)

https://github.com/user-attachments/assets/665f20dc-9795-4c29-aa73-617999b0abfd

With sound: the build, a beat of silence, then the drop, where the wax swells and the bass climbs the
spectrum. The track is an original drumstep piece made for this demo with
[ACE-Step 1.5](https://github.com/ACE-Music/ACE-Step-1.5) (MIT).

A spectrum that looks and moves like Easy Effects', an oscilloscope and a
stereometer in one window, over a backdrop the music plays: the bass pulses
lava-lamp wax, the voice speaks through a mouth drawn in ridgelines, and the
treble catches the light.

kinda-mid began as a fork of [OpenMeters](https://github.com/httpsworldview/openmeters)
by Maika Namuo and keeps all of its meters. See [Credits](#credits).

## How it moves

Every layer drifts on its own clock; the music only changes how big, bright or
open it is, through springs and smoothed envelopes, so it stays calm to look at.

| Part of the music | What it does |
| --- | --- |
| **Bass** (30-120 Hz) | Lava-lamp wax (or soft Halo lights) swells and merges on every hit; it follows the attacks, so even a held 808 pulses. |
| **Mids** (250 Hz-4 kHz) | A mouth in ridgelines speaks: the voice's first formant opens the jaw, the second spreads the lips for "ee" or rounds them for "oo". |
| **Treble** (4-16 kHz) | The wax's rim catches light, as a sheen. |

Each band has its own automatic gain, so it moves the same in a quiet song and a
loud one.

**On the beat.** With Beats on (off by default), the wax or the lights stop following
the bass level and swell on the song's beats, biggest on the first beat of each bar. A
small neural network listens on your GPU, and a clock predicts the next beats, so the
swell lands with the hit instead of after it.

## The meters

- **Smooth spectrum** modelled on Easy Effects 8.3.3: log-spaced power bands
  (100 by default, 20 Hz - 20 kHz) drawn as a spline, with an automatic level
  range that follows the music. Optionally, bands rise fast and fall about
  20 dB/s, and are smoothed one critical band wide (an octave in the deep bass, a
  sixth in the treble), so the curve stops flickering.
- **Stacked layout**: the spectrum across the top, the oscilloscope and
  stereometer beneath, and no walls between them. Dips sink past the
  spectrum's floor, its glow and grid fade out, and the scope's trace dissolves
  at its ends.
- **Open floor**: the spectrum and the scope each get the whole width, the stereometer
  rises behind the scope as a half-disc, and the loudness meter, if on, is a small
  readout in the corner: the level, the held peak (red within 1 dB of clipping) and a
  hairline from -40 to 0 dB. Its settings choose what is read (LUFS, RMS or true peak).
- Everything else from OpenMeters: line and bar spectrum, spectrogram, waveform,
  loudness (EBU R 128), bar mode, pop-out windows, themes.

Every new option defaults to OpenMeters' behaviour, so an OpenMeters
configuration looks the same until you change it.

## Installation

Packages for Linux (`.deb`, `.rpm`, `.tar.xz`) and a zip for Windows are on the
[releases page](https://github.com/tyler-void/kinda-mid/releases/latest).

You need a Linux desktop on Wayland or X11, PipeWire 0.3.77 or newer, and a
Vulkan (recommended) or OpenGL/EGL driver. Bar mode also needs a Wayland
compositor with `zwlr_layer_shell_v1`.

Build from source with a Rust toolchain from [rustup](https://rustup.rs/) (the
version in `Cargo.toml`'s `rust-version`), plus `clang`, `pkgconf` and the PipeWire
headers:

```bash
git clone https://github.com/tyler-void/kinda-mid
cd kinda-mid
cargo build --release      # add --features beats for beat tracking, as the releases have
./target/release/kinda-mid
```

### Windows

kinda-mid runs on Windows 10 and 11 and meters whatever an output device plays
(WASAPI loopback), drawing with Direct3D 12 or Vulkan. Two things are
Linux-only: choosing individual applications (the Applications mode records the
whole default output instead) and bar mode.

Install Rust and the MSVC build tools, then build:

```powershell
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
git clone https://github.com/tyler-void/kinda-mid
cd kinda-mid
cargo build --release
.\target\release\kinda-mid.exe
```

## Configuration

Settings live in `$XDG_CONFIG_HOME/kinda-mid/` (default `~/.config/kinda-mid/`;
on Windows `%APPDATA%\kinda-mid\`) as `settings.json` and `themes/*.json`; both
reload while kinda-mid runs. On the first start, an existing
`openmeters` folder beside it is copied over and left alone.
Right-click a meter for its settings; Ctrl+Shift+H opens the configuration page.

The look in the demo:

```json
{
  "main_window": { "layout": "stacked", "spectrum_share": 60, "backdrop": "lava" },
  "visuals": {
    "width_basis": { "oscilloscope": 1150, "stereometer": 570 },
    "modules": {
      "spectrum": { "config": {
        "display_mode": "smooth", "min_frequency": 20, "max_frequency": 20000,
        "auto_range": true, "auto_range_span_db": 48, "tilt_db": 4.5,
        "smooth_rise": 0.03, "smooth_fall": 0.22, "band_smoothing": true,
        "line_width": 1.5
      } }
    }
  }
}
```

- `main_window.backdrop`: `plain`, `halo` or `lava`.
- `main_window.beats` (off by default): a `halo` or `lava` backdrop swells on the
  beats. The first time, kinda-mid downloads the model (9 MB) from this repository's
  releases, checks it, and keeps it in your data folder; nothing you play leaves your
  computer. It needs a GPU with Vulkan (Linux) or Direct3D 12 (Windows); if yours
  computes the model wrongly, Beats stays off and the settings say so.
- `main_window.beat_offset_ms` (0): raise it if the swell comes before you hear the
  beat, as with Bluetooth; lower it if it comes after.
- `smooth_rise` / `smooth_fall`: how fast a band rises and falls, in seconds
  (0 follows every frame, as Easy Effects does); 0.22 falls about 20 dB/s.
- `band_smoothing`: spreads each band over one critical band of hearing.
- `afterglow` (spectrum, off by default): the line's last few seconds rise
  into the sky above it as soft light; line and smooth displays only.
- `melody_thread` (off by default): the melody's pitch drips off the spectrum
  line as a thin lavender thread. The pitch comes from the whole mix, so it is
  rough: it follows whatever harmonic sound leads.
- `band_colours` (spectrum, off by default): the line in the oscilloscope's
  segment colours, peach below 250 Hz, pink to 4 kHz, mauve above, so each
  part sits over its scope segment; line and smooth displays only.
- `tilt_db`: dB per octave around 1 kHz; 4.5 makes typical music look level.
- `visuals.width_basis` values are pixel-scale weights, each floored at its
  meter's minimum width: use values like 1150 and 570, not 3 and 1.
- Theme: `spectrum_line` sets the spectrum's line colour (for example
  `"#F5C2E7"`).

The complete configuration behind the demo, with its Catppuccin Mocha Pink
theme, is in [`docs/sample-config/`](docs/sample-config/), and in the `config`
folder of the Windows zip. To use it, copy `settings.json` and `themes/` into
your settings folder (`%APPDATA%\kinda-mid\` on Windows, `~/.config/kinda-mid/`
on Linux) while kinda-mid is closed; `INSTALL.txt` beside them walks through it.
Its window is 1720×1440, half of a 3440×1440 screen: change `main_window.width`
and `height` to fit yours.

Values outside the GUI's ranges are accepted; unknown keys are logged and
dropped. To reset, delete `settings.json` while kinda-mid is closed.

To force a renderer: `WGPU_BACKEND=vulkan kinda-mid`, `WGPU_BACKEND=gl kinda-mid`,
or `LIBGL_ALWAYS_SOFTWARE=1 WGPU_BACKEND=gl kinda-mid` for Mesa's llvmpipe.

## Credits

**kinda-mid is built on [OpenMeters](https://github.com/httpsworldview/openmeters)
by Maika Namuo.** Its audio capture, analysis, meters and interface are
OpenMeters' work, and its source files keep their original copyright notices.
If you like the meters themselves, go star OpenMeters.

The Smooth spectrum follows [Easy Effects](https://github.com/wwmm/easyeffects).
The backdrop's lights, grain and Catppuccin Mocha colours come from the author's
own designs, and its ridgelines are a nod to Joy Division's *Unknown Pleasures*
and the CP 1919 pulsar plot.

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

- B. Juhász, G. Widmer and J. Schlüter, "[Beat This! Live - Online Beat and
  Downbeat Tracking by Predicting the Future](https://arxiv.org/abs/2611.34277)",
  ISMIR 2026: the beat model (Live Zero), its code and weights MIT ([CPJKU/beat_this_live](https://github.com/CPJKU/beat_this_live)).

### Libraries

- **ONNX Runtime** (<https://github.com/microsoft/onnxruntime>) and **Dawn**
  (<https://dawn.googlesource.com/dawn>), through **ort**
  (<https://github.com/pykeio/ort>), for beat tracking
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
