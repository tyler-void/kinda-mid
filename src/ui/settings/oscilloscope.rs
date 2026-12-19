// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use super::{fmt_ms, set, settings_messages, settings_pane, settings_view};
use crate::persistence::settings::OscilloscopeSettings;
use crate::ui::widgets::{SliderRange, pick, toggle};
use crate::util::audio::Channel;
use crate::visuals::options::{BandLayout, ScopeStyle};
use crate::visuals::oscilloscope::processor::{DEFAULT_STABLE_CYCLES, TriggerMode};
use std::fmt;

settings_pane!(
    OscilloscopeSettings,
    extra_from_settings(settings) {
        num_cycles: usize = match settings.trigger_mode {
            TriggerMode::Stable { num_cycles } => num_cycles,
            TriggerMode::ZeroCrossing => DEFAULT_STABLE_CYCLES,
        },
    }
);

const DURATION_RANGE: SliderRange = SliderRange::new(0.005, 0.1, 0.001);
const PERSISTENCE_RANGE: SliderRange = SliderRange::new(0.0, 1.0, 0.01);
const LINE_WIDTH_RANGE: SliderRange = SliderRange::new(0.5, 4.0, 0.1);
const CYCLES_RANGE: SliderRange = SliderRange::new(1.0, 4.0, 1.0);
const LOW_CROSSOVER_RANGE: SliderRange = SliderRange::new(60.0, 800.0, 10.0);
const HIGH_CROSSOVER_RANGE: SliderRange = SliderRange::new(1000.0, 10000.0, 100.0);
const BASS_WINDOW_RANGE: SliderRange = SliderRange::new(0.02, 0.25, 0.005);
const MID_WINDOW_RANGE: SliderRange = SliderRange::new(0.003, 0.06, 0.001);
const PHOSPHOR_RANGE: SliderRange = SliderRange::new(0.0, 0.5, 0.01);

#[derive(Clone, Copy, PartialEq)]
struct TriggerSourceChoice(Channel);

impl fmt::Display for TriggerSourceChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            Channel::None => "Channel-dependent",
            channel => channel.label(),
        })
    }
}

settings_messages!(pane, settings, value {
    SegmentDuration(f32) => settings.segment_duration.set(value);
    Persistence(f32) => settings.persistence_time_constant.set(value);
    LineWidth(f32) => settings.line_width.set(value);
    Preset(TriggerPreset) => {
        let mode = match value {
            TriggerPreset::Stable => TriggerMode::Stable { num_cycles: pane.num_cycles },
            TriggerPreset::ZeroCrossing => TriggerMode::ZeroCrossing,
        };
        set(&mut settings.trigger_mode, mode)
    };
    NumCycles(usize) => match settings.trigger_mode {
        TriggerMode::Stable { .. } => {
            pane.num_cycles = value;
            set(&mut settings.trigger_mode, TriggerMode::Stable { num_cycles: value })
        }
        TriggerMode::ZeroCrossing => false,
    };
    TriggerSource(Channel) => set(&mut settings.trigger_source, value);
    Channel1(Channel) => set(&mut settings.channel_1, value);
    Channel2(Channel) => set(&mut settings.channel_2, value);
    Stacked(bool) => set(&mut settings.stacked, value);
    Keyline(bool) => set(&mut settings.keyline, value);
    Bands(bool) => set(&mut settings.bands, value);
    Layout(BandLayout) => set(&mut settings.band_layout, value);
    Style(ScopeStyle) => set(&mut settings.style, value);
    CrossoverLow(f32) => settings.crossover_low.set(value);
    CrossoverHigh(f32) => settings.crossover_high.set(value);
    BassWindow(f32) => settings.bass_window.set(value);
    MidWindow(f32) => settings.mid_window.set(value);
    BandGain(bool) => set(&mut settings.band_gain, value);
    Phosphor(f32) => settings.phosphor.set(value);
});

settings_view! {
    pane as settings {
        let (preset, duration_label, cycles) = match settings.trigger_mode {
            TriggerMode::ZeroCrossing => (TriggerPreset::ZeroCrossing, "Segment duration", None),
            TriggerMode::Stable { num_cycles } => (
                TriggerPreset::Stable,
                "Fallback duration",
                Some(slider!(
                    "Cycles", num_cycles as f32, CYCLES_RANGE,
                    |value| NumCycles(value.round() as usize), num_cycles.to_string()
                )),
            ),
        };
        let channels = Channel::ALL.iter().copied().filter(|&channel| channel != Channel::None);
        let sources: Vec<_> = [Channel::None].into_iter().chain(channels).map(TriggerSourceChoice).collect();
        let trigger = form!(
            pick("Mode", TriggerPreset::ALL, preset, Preset);
            pick(
                "Trigger source", sources, TriggerSourceChoice(settings.trigger_source),
                |choice| TriggerSource(choice.0)
            );
            cycles;
            slider!(
                duration_label, settings.segment_duration.get(), DURATION_RANGE, SegmentDuration,
                fmt_ms(settings.segment_duration.get(), 1)
            );
        );
    }
    "Signal" => form!(
        pick("Channel 1", Channel::ALL, settings.channel_1, Channel1);
        pick("Channel 2", Channel::ALL, settings.channel_2, Channel2);
    );
    "Trigger" => trigger;
    "Bands" => form!(
        toggle("3-band (channel 1)", settings.bands, Bands);
        settings.bands.then(|| pick("Layout", BandLayout::ALL, settings.band_layout, Layout));
        settings.bands.then(|| slider!(
            "Bass / mid", settings.crossover_low.get(), LOW_CROSSOVER_RANGE, CrossoverLow,
            "{:.0} Hz"
        ));
        settings.bands.then(|| slider!(
            "Mid / treble", settings.crossover_high.get(), HIGH_CROSSOVER_RANGE, CrossoverHigh,
            "{:.0} Hz"
        ));
        settings.bands.then(|| slider!(
            "Bass window", settings.bass_window.get(), BASS_WINDOW_RANGE, BassWindow,
            fmt_ms(settings.bass_window.get(), 0)
        ));
        settings.bands.then(|| slider!(
            "Mid window", settings.mid_window.get(), MID_WINDOW_RANGE, MidWindow,
            fmt_ms(settings.mid_window.get(), 0)
        ));
        settings.bands.then(|| toggle("Automatic gain", settings.band_gain, BandGain));
        settings.bands.then(|| slider!(
            "Phosphor", settings.phosphor.get(), PHOSPHOR_RANGE, Phosphor,
            fmt_ms(settings.phosphor.get(), 0)
        ));
    );
    "Display" => form!(
        (!settings.bands).then(|| pick("Style", ScopeStyle::ALL, settings.style, Style));
        toggle("Stacked", settings.stacked, Stacked);
        slider!("Line width", settings.line_width.get(), LINE_WIDTH_RANGE, LineWidth, "{:.1} px");
        toggle("Keyline", settings.keyline, Keyline);
        slider!(
            "Persistence", settings.persistence_time_constant.get(), PERSISTENCE_RANGE,
            Persistence, fmt_ms(settings.persistence_time_constant.get(), 0)
        );
    );
}

crate::macros::choice_enum!(pub(in crate::ui) enum TriggerPreset {
    ZeroCrossing => "Zero-crossing",
    Stable => "Stable",
});
