// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use super::{
    DB_FLOOR_RANGE, FFT_OPTIONS, HOP_DIVISORS, fmt_ms, get_closest_hop_divisor, quarter_turn_label,
    quarter_turn_slider, set, settings_messages, settings_pane, settings_view, tilt_slider,
    update_fft_size, update_hop_divisor,
};
use crate::persistence::settings::SpectrumSettings;
use crate::ui::widgets::{SliderRange, chip, pick, toggle};
use crate::util::Finite;
use crate::util::audio::{Channel, FrequencyScale, Seconds};
use crate::visuals::options::{
    self, PeakLabelMode, SpectrumDisplayMode, SpectrumWeightingMode as WeightingMode,
};
use crate::visuals::spectrum::processor::{
    AveragingMode, DEFAULT_SPECTRUM_PEAK_DECAY, DEFAULT_SPECTRUM_TIME_CONSTANT,
};

const TIME_CONSTANT_RANGE: SliderRange = SliderRange::new(0.0, 1.0, 0.005);
const DECAY_RANGE: SliderRange = SliderRange::new(0.0, 120.0, 0.5);
const BARS_RANGE: SliderRange = SliderRange::new(8.0, 128.0, 1.0);
const SMOOTH_POINTS_RANGE: SliderRange = SliderRange::new(16.0, 400.0, 4.0);
const RISE_RANGE: SliderRange = SliderRange::new(0.0, 0.25, 0.005);
const FALL_RANGE: SliderRange = SliderRange::new(0.0, 1.5, 0.01);
const AUTO_SPAN_RANGE: SliderRange = SliderRange::new(6.0, 60.0, 1.0);
const LINE_WIDTH_RANGE: SliderRange = SliderRange::new(0.5, 4.0, 0.1);
const GAP_RANGE: SliderRange = SliderRange::new(options::BarGap::MIN, options::BarGap::MAX, 0.05);

crate::macros::choice_enum!(pub(in crate::ui) enum AvgMode {
    None => "None",
    Exponential => "Exponential",
    PeakHold => "Peak hold",
});

crate::macros::choice_enum!(pub(in crate::ui) enum FrequencyDirection {
    LowToHigh => "Low -> High",
    HighToLow => "High -> Low",
});

// The pane remembers each mode's parameter while another mode is active.
settings_pane!(
    SpectrumSettings,
    extra_from_settings(settings) {
        time_constant: Seconds = match settings.averaging {
            AveragingMode::Exponential { time_constant } => time_constant,
            _ => DEFAULT_SPECTRUM_TIME_CONSTANT,
        },
        peak_decay: Finite = match settings.averaging {
            AveragingMode::PeakHold { decay_per_second } => decay_per_second,
            _ => DEFAULT_SPECTRUM_PEAK_DECAY,
        },
    }
);

fn averaging(mode: AvgMode, time_constant: Seconds, decay_per_second: Finite) -> AveragingMode {
    match mode {
        AvgMode::None => AveragingMode::None,
        AvgMode::Exponential => AveragingMode::Exponential { time_constant },
        AvgMode::PeakHold => AveragingMode::PeakHold { decay_per_second },
    }
}

settings_messages!(pane, settings, value {
    FftSize(usize) => update_fft_size(&mut settings.fft_size, &mut settings.hop_size, value);
    HopDivisor(usize) => update_hop_divisor(settings.fft_size, &mut settings.hop_size, value);
    Source(Channel) => set(&mut settings.source, value);
    SecondarySource(Channel) => set(&mut settings.secondary_source, value);
    Scale(FrequencyScale) => set(&mut settings.frequency_scale, value);
    Direction(FrequencyDirection) => {
        set(&mut settings.reverse_frequency, value == FrequencyDirection::HighToLow)
    };
    Rotation(i8) => set(&mut settings.rotation, value);
    Display(SpectrumDisplayMode) => set(&mut settings.display_mode, value);
    Weighting(WeightingMode) => set(&mut settings.weighting_mode, value);
    SecondaryWeighting(WeightingMode) => set(&mut settings.secondary_weighting_mode, value);
    Averaging(AvgMode) => {
        set(&mut settings.averaging, averaging(value, pane.time_constant, pane.peak_decay))
    };
    AvgTimeConstant(f32) => {
        matches!(settings.averaging, AveragingMode::Exponential { .. })
            && pane.time_constant.set(value)
            && set(&mut settings.averaging, AveragingMode::Exponential {
                time_constant: pane.time_constant,
            })
    };
    PeakDecay(f32) => {
        matches!(settings.averaging, AveragingMode::PeakHold { .. })
            && pane.peak_decay.set(value)
            && set(&mut settings.averaging, AveragingMode::PeakHold {
                decay_per_second: pane.peak_decay,
            })
    };
    ShowGrid(bool) => set(&mut settings.show_grid, value);
    Keyline(bool) => set(&mut settings.keyline, value);
    PeakLabel(PeakLabelMode) => set(&mut settings.peak_label, value);
    FloorDb(f32) => settings.floor_db.set(value);
    TiltDb(f32) => settings.tilt_db.set(value);
    BarCount(usize) => set(&mut settings.bar_count, value);
    BarGap(f32) => settings.bar_gap.set(value);
    SmoothPoints(usize) => set(&mut settings.smooth_points, value);
    SmoothRise(f32) => settings.smooth_rise.set(value);
    SmoothFall(f32) => settings.smooth_fall.set(value);
    BandSmoothing(bool) => set(&mut settings.band_smoothing, value);
    AdaptiveFall(bool) => set(&mut settings.adaptive_fall, value);
    AutoRange(bool) => set(&mut settings.auto_range, value);
    AutoRangeSpan(f32) => settings.auto_range_span_db.set(value);
    LineWidth(f32) => settings.line_width.set(value);
    Afterglow(bool) => set(&mut settings.afterglow, value);
    MelodyThread(bool) => set(&mut settings.melody_thread, value);
    BandColours(bool) => set(&mut settings.band_colours, value);
});

settings_view! {
    pane as settings {
        use FrequencyDirection::{HighToLow, LowToHigh};
        let primary = settings.source != Channel::None;
        let secondary = settings.secondary_source != Channel::None;
        let bars = settings.display_mode == SpectrumDisplayMode::Bar;
        let smooth = settings.display_mode == SpectrumDisplayMode::Smooth;
        let hop_divisor = get_closest_hop_divisor(settings.fft_size.get(), settings.hop_size.get());
        let direction = if settings.reverse_frequency { HighToLow } else { LowToHigh };

        let (avg_mode, averaging) = match settings.averaging {
            AveragingMode::None => (AvgMode::None, None),
            AveragingMode::Exponential { time_constant } => (AvgMode::Exponential, Some(slider!(
                "Time constant", time_constant.get(), TIME_CONSTANT_RANGE, AvgTimeConstant,
                fmt_ms(time_constant.get(), 0)
            ))),
            AveragingMode::PeakHold { decay_per_second } => (AvgMode::PeakHold, Some(slider!(
                "Peak decay", decay_per_second.get(), DECAY_RANGE, PeakDecay, "{:.1} dB/s"
            ))),
        };
    }
    "Sources" => form!(
        pick("Primary source", Channel::ALL, settings.source, Source);
        primary.then(|| {
            pick("Primary weighting", WeightingMode::ALL, settings.weighting_mode, Weighting)
        });
        pick("Secondary source", Channel::ALL, settings.secondary_source, SecondarySource);
        secondary.then(|| pick(
            "Secondary weighting", WeightingMode::ALL,
            settings.secondary_weighting_mode, SecondaryWeighting
        ));
    );
    "View" => form!(
        pick("Frequency scale", FrequencyScale::ALL, settings.frequency_scale, Scale);
        pick("Display", SpectrumDisplayMode::ALL, settings.display_mode, Display);
        slider!("Line width", settings.line_width.get(), LINE_WIDTH_RANGE, LineWidth, "{:.1} px");
        (!bars).then(|| toggle("Afterglow", settings.afterglow, Afterglow));
        (!bars).then(|| toggle("Band colours", settings.band_colours, BandColours));
        pick("Averaging", AvgMode::ALL, avg_mode, Averaging);
        averaging;
        smooth.then(|| slider!(
            "Rise", settings.smooth_rise.get(), RISE_RANGE, SmoothRise,
            fmt_ms(settings.smooth_rise.get(), 0)
        ));
        smooth.then(|| slider!(
            "Fall", settings.smooth_fall.get(), FALL_RANGE, SmoothFall,
            fmt_ms(settings.smooth_fall.get(), 0)
        ));
        smooth.then(|| toggle(
            "Frequency smoothing", settings.band_smoothing, BandSmoothing
        ));
        smooth.then(|| toggle("Adaptive fall", settings.adaptive_fall, AdaptiveFall));
        slider!("Noise floor", settings.floor_db.get(), DB_FLOOR_RANGE, FloorDb, "{:.0} dB");
        toggle("Automatic level range", settings.auto_range, AutoRange);
        settings.auto_range.then(|| slider!(
            "Minimum span", settings.auto_range_span_db.get(), AUTO_SPAN_RANGE, AutoRangeSpan,
            "{:.0} dB"
        ));
        tilt_slider(settings.tilt_db.get(), TiltDb);
    );
    "Analysis" [[
        chip(format!("FFT {}", settings.fft_size.get())),
        chip(format!("Hop 1/{hop_divisor}")),
    ]] => form!(
        pick("FFT size", &FFT_OPTIONS[..], settings.fft_size.get(), FftSize);
        pick("Hop divisor", &HOP_DIVISORS[..], hop_divisor, HopDivisor);
    );
    "Details" [[
        bars.then(|| format!("{} bars", settings.bar_count)),
        smooth.then(|| format!("{} bands", settings.smooth_points)),
        settings.auto_range.then(|| "Auto range".into()),
        settings.reverse_frequency.then(|| "Reversed".into()),
        (settings.rotation != 0).then(|| quarter_turn_label(settings.rotation)),
        settings.show_grid.then(|| "Grid".into()),
        (!bars && settings.keyline).then(|| "Keyline".into()),
        settings.melody_thread.then(|| "Melody thread".into()),
        (primary && settings.peak_label != PeakLabelMode::Off).then(|| "Peak label".into()),
    ].into_iter().flatten().map(chip)] => form!(
        pick("Direction", FrequencyDirection::ALL, direction, Direction);
        quarter_turn_slider(settings.rotation, Rotation);
        toggle("Frequency grid", settings.show_grid, ShowGrid);
        (!bars).then(|| toggle("Keyline", settings.keyline, Keyline));
        (!bars).then(|| toggle("Melody thread", settings.melody_thread, MelodyThread));
        primary.then(|| pick("Peak label", PeakLabelMode::ALL, settings.peak_label, PeakLabel));
        bars.then(|| slider!(
            "Bar count", settings.bar_count as f32, BARS_RANGE,
            |value| BarCount(value.round() as usize), settings.bar_count.to_string()
        ));
        bars.then(|| slider!(
            "Bar gap", settings.bar_gap.get(), GAP_RANGE, BarGap,
            format!("{:.0}%", settings.bar_gap.get() * 100.0)
        ));
        smooth.then(|| slider!(
            "Bands", settings.smooth_points as f32, SMOOTH_POINTS_RANGE,
            |value| SmoothPoints(value.round() as usize), settings.smooth_points.to_string()
        ));
    );
}
