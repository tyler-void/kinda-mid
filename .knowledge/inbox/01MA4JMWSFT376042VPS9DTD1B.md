---
id: "01MA4JMWSFT376042VPS9DTD1B"
kind: "decision"
summary: "Smooth spectrum follows Easy Effects 8.3.3 (power bands, auto range, spline), with a ceiling above 0 dB"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "src/visuals/spectrum/state.rs"
  - "src/visuals/spectrum/render.rs"
  - "src/persistence/visuals.rs"
  - "src/ui/settings/spectrum.rs"
  - "src/visuals.rs"
supersedes: "01MA4DPWX0R7ZRFEHRXMEBPCEJ"
rejected:
  - "mean of per-bin dB in equal x slots (first attempt): calm but flat; dB-averaging buries the peaks"
  - "maximum per slot: spiky, the same problem as the per-pixel extrema"
  - "longer time averaging: sluggish; Easy Effects itself decays in 5 ms"
  - "a top capped at 0 dB, as in Easy Effects: band power sums above full scale in loud music and the peaks were flattened"
  - "9 dB of footroom under the bottom percentile: hid the dips; in the stacked layout they now sink below the floor instead"
---

The owner wanted the spectrum to look and move like Easy Effects' (their reference on the same desk). Easy Effects 8.3.3 (`src/spectrum_dsp.cpp`, `spectrum_dsp.hpp`, `contents/ui/EeChart.qml`) does three things, and Smooth mode does the same:

1. **Bands:** `smooth_points` (default 100) log-spaced centres across the displayed range; each band reaches geometrically halfway to its neighbours. Its level is the power integrated across the FFT bins it covers (trapezoids, interpolated at the edges), and a band narrower than one bin takes one bin's worth at its density. See `band_levels`.
2. **Automatic level range** (`auto_range`, off by default): bottom = 10th-percentile band, top = loudest band + 3 dB; the top rises at once and falls back with a 2 s time constant, the bottom moves with 1.5 s; the span is at least `auto_range_span_db`. See `AutoRange`. The range is held in `db_range` and used by the curve, the peak label and the hover readout alike.
3. **Drawing:** a Catmull-Rom spline through the band points (Easy Effects uses a Qt `SplineSeries`). See `spline` in render.rs.

**One deliberate difference:** the range lies within `floor_db..=AUTO_CEILING_DB` (+24 dB), not Easy Effects' `..=0 dB`. A band's level is its summed power, which loud, dense music takes above full scale; with a 0 dB cap the scale could not rise to fit and the peaks were drawn flat-topped (seen 2026-12-18).

Below the bottom, levels go negative instead of being clamped when the spectrum has room under its plot (`set_overflow`, the stacked layout); otherwise they rest on the floor as in Easy Effects.

Also: `min_frequency` / `max_frequency` (Easy Effects shows 20 Hz - 20 kHz) and `line_width`. Every option defaults to upstream's behaviour (10 Hz to Nyquist, fixed range, Line mode, 1 px), so existing configs look the same.
