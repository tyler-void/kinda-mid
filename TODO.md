# To do

## Oscilloscope: automatic gain

The oscilloscope draws the waveform at its true size, so quiet sources barely move
it. A YouTube video measured on Windows peaked near -23 dBFS (RMS -36 to -40 dBFS),
about 14 dB below a YouTube Music track, and its trace was nearly flat while the
spectrum, which has `auto_range`, looked normal.

- An optional automatic gain, off by default so existing configurations look the
  same, that scales the trace toward a target peak.
- Smooth it like the backdrop's per-band gains: fast enough to follow a song,
  slow enough not to pump on transients, and capped so silence and noise are
  not blown up.
- Show the applied gain (or keep the axis labels true to the signal) so the
  trace does not misreport levels.
