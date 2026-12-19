---
id: "01MA6Z1YK1MNE8NGKRWAYAGKQH"
kind: "decision"
summary: "offline analysis runs the app's own DSP per video frame; onsets from log flux; stereo placement gated by level"
provenance:
  origin: "contemporaneous"
  date: "2026-12-19"
paths:
  - "src/visuals/analysis.rs"
  - "src/visuals/onset.rs"
  - "src/visuals/stereo_bands.rs"
  - "src/visuals/envelopes.rs"
  - "examples/analyze.rs"
rejected:
  - "onsets from the bass envelope alone (the BassAttack the wax uses): it follows the kick only; a snare, a chord or a consonant would start nothing"
  - "flux on linear magnitudes: the loudest band (the kick's) dominates the sum; log1p compression lets a quiet treble attack count about as much"
  - "pan and width ungated: in near-silence both ratios divide by almost zero and swing to anything"
---

Owner's rules, 2026-12-19, for the desk-mode prototypes, which must read the same data as the current look.

- **src/visuals/analysis.rs** (public as `kinda_mid::analysis`; examples/analyze.rs is its command line): record i is what a video frame at i/fps shows. The spectrum's processor and state run as live, loading the spectrum settings through the app's own parser from a settings folder. The spectrum state eases per snapshot on `snapshot.elapsed` (whole hops of audio time), as live; at 60 fps with hop 512 that is one snapshot per frame and a mean dt of 1/60 s (measured: 0.0167 over 4,790 snapshots). The backdrop takes `HaloState::advance(1/fps)` per record. Output: little-endian f32 records plus a JSON header naming each field's offset and every constant. Analysis output is media: it stays in media-src/ (git-ignored), never committed.
- **src/visuals/onset.rs**: spectral flux, the mean over bins of max(0, L_t - L_{t-1}) with L = log1p(100|X|) (2048-point Hann, 5 ms hop), normalised by a running peak (1.5 s release, floor 0.02). Two forms: an envelope in the shared family (40 ms attack; release `ONSET_RELEASE_S` = the bass release, 300 ms, added to src/visuals/envelopes.rs) for things that pulse, and discrete events, peak-picked (local max over ±2 frames, 0.08 above the mean of the 20 frames before, 50 ms cooldown; 10 ms latency), stamped at the window's centre, for things that start.
- **src/visuals/stereo_bands.rs**: left and right through the oscilloscope's LR4 crossovers (200 Hz / 4 kHz); per band pan = (R - L)/(R + L) and width = side/(mid + side) of the band RMS, eased with the band's release. Below a level gate per band (-55/-60/-65 dBFS, bass to treble) the last values are held.
