---
id: "01MA4DPWX0R7ZRFEHRXMEBPCEJ"
kind: "decision"
summary: "Smooth spectrum mode copies Easy Effects 8.3.3: log power bands, auto level range, spline"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "src/visuals/spectrum/state.rs"
  - "src/visuals/spectrum/render.rs"
  - "src/persistence/visuals.rs"
  - "src/ui/settings/spectrum.rs"
  - "src/visuals.rs"
rejected:
  - "mean of per-bin dB in equal x slots (first attempt): calm but flat; dB-averaging buries the peaks"
  - "maximum per slot: spiky, the same problem as the per-pixel extrema"
  - "longer time averaging: sluggish; Easy Effects itself decays in 5 ms"
---

The owner wanted OpenMeters' spectrum to look and move like Easy Effects' (their reference on the same desk). Easy Effects 8.3.3 (`src/spectrum_dsp.cpp`, `spectrum_dsp.hpp`, `contents/ui/EeChart.qml`) does three things, and Smooth mode now does the same:

1. **Bands:** `smooth_points` (default 100) log-spaced centres across the displayed range; each band reaches geometrically halfway to its neighbours. Its level is the power integrated across the FFT bins it covers (trapezoids, interpolated at the edges), and a band narrower than one bin takes one bin's worth at its density. See `band_levels`.
2. **Automatic level range** (`auto_range`, off by default): bottom = 10th-percentile band, top = loudest band + 3 dB; the top rises at once and falls back with a 2 s time constant, the bottom moves with 1.5 s; the span is at least `auto_range_span_db` and stays within `floor_db..=0 dB`. See `AutoRange`. The range is held in `db_range` and used by the curve, the peak label and the hover readout alike, so all three read the same scale.
3. **Drawing:** a Catmull-Rom spline through the band points (Easy Effects uses a Qt `SplineSeries`). See `spline` in render.rs.

Also new: `min_frequency` / `max_frequency` (Easy Effects shows 20 Hz - 20 kHz). Every new option defaults to upstream's behaviour (10 Hz to Nyquist, fixed range, Line mode), so existing configs look the same. The x-position cache key now includes the minimum frequency, because it is no longer a constant.
