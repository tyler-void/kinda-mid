// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use super::lossy;
use crate::domain::visuals::VisualKind;
use crate::util::Finite;
use crate::util::audio::{
    Channel, DISPLAY_MIN_HZ, FftSize, FrequencyScale, NegativeDb, Seconds, WindowKind,
};
use crate::visuals::options::{
    BandLayout, BarGap, CorrelationMeterMode, CorrelationMeterSide, DotRadius, EighthTurns,
    MeterMode, PeakLabelMode, PianoRollOverlay, ScopeStyle, ScrollSpeed, SpectrumDisplayMode,
    SpectrumWeightingMode, StereometerMode, StereometerScale, Takens, WaveformColorMode,
    WaveformHistoryMode,
};
use crate::visuals::{
    oscilloscope::processor::{OscilloscopeConfig, TriggerMode},
    spectrogram::processor::SpectrogramConfig,
    spectrum::processor::{AveragingMode, SpectrumConfig},
    stereometer::processor::{Bands as StereometerBands, StereometerConfig},
    waveform::processor::{Bands as WaveformBands, DEFAULT_BAND_DB_FLOOR, WaveformConfig},
};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::num::NonZeroUsize;

crate::macros::bounded! {
    // A pane's share of the row when it resizes.
    pub struct WidthBasis(f32) in f32::MIN_POSITIVE..=f32::MAX;
}

lossy::settings_struct! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    pub struct PopoutWindowSettings {
        pub width: u32 = 0,
        pub height: u32 = 0,
        #[serde(skip_serializing_if = "std::clone::Clone::clone")]
        pub popped_out: bool = true,
    }
}

crate::macros::default_struct! {
    #[derive(Debug, Clone, PartialEq, Serialize)]
    pub struct VisualSettings {
        modules: BTreeMap<VisualKind, ModuleSettings> = VisualKind::ALL.iter().map(|&kind| {
            (kind, ModuleSettings { enabled: true, ..ModuleSettings::new(kind) })
        }).collect(),
        pub order: Vec<VisualKind> = Vec::new(),
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        pub width_basis: BTreeMap<VisualKind, WidthBasis> = BTreeMap::new(),
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        pub popouts: BTreeMap<VisualKind, PopoutWindowSettings> = BTreeMap::new(),
    }
}

impl VisualSettings {
    pub(super) fn read_fields(map: &mut Map<String, Value>, out: &mut Self, scope: &str) {
        let modules = ModuleSettings::from_value_lossy;
        lossy::keyed(map, "modules", &mut out.modules, scope, modules);
        lossy::list(map, "order", &mut out.order, scope);
        let basis = |_, value, scope: &str| lossy::value(value, scope);
        lossy::keyed(map, "width_basis", &mut out.width_basis, scope, basis);
        let popout = |_, value, scope: &str| {
            let popout = PopoutWindowSettings::default();
            lossy::read(value, scope, popout, PopoutWindowSettings::read_fields)
        };
        lossy::keyed(map, "popouts", &mut out.popouts, scope, popout);
    }

    pub(crate) fn config(&self, kind: VisualKind) -> VisualConfig {
        self.modules
            .get(&kind)
            .map_or_else(|| VisualConfig::default_for(kind), |module| module.config)
    }

    pub(crate) fn is_enabled(&self, kind: VisualKind) -> bool {
        self.modules.get(&kind).is_some_and(|module| module.enabled)
    }

    pub(crate) fn popped_out(&self, kind: VisualKind) -> bool {
        self.popouts
            .get(&kind)
            .is_some_and(|popout| popout.popped_out)
    }

    pub(crate) fn popout_mut(&mut self, kind: VisualKind) -> &mut PopoutWindowSettings {
        self.popouts.entry(kind).or_default()
    }

    fn module_mut(&mut self, kind: VisualKind) -> &mut ModuleSettings {
        self.modules
            .entry(kind)
            .or_insert_with(|| ModuleSettings::new(kind))
    }

    pub(crate) fn set_enabled(&mut self, kind: VisualKind, enabled: bool) {
        self.module_mut(kind).enabled = enabled;
    }

    pub(crate) fn set_config(&mut self, config: VisualConfig) {
        let kind = config.kind();
        self.module_mut(kind).config = config;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
struct ModuleSettings {
    enabled: bool,
    config: VisualConfig,
}

impl ModuleSettings {
    fn new(kind: VisualKind) -> Self {
        Self {
            enabled: false,
            config: VisualConfig::default_for(kind),
        }
    }

    fn from_value_lossy(kind: VisualKind, value: Value, scope: &str) -> Option<Self> {
        lossy::read(value, scope, Self::new(kind), |map, out, scope| {
            lossy::field(map, "enabled", &mut out.enabled, scope);
            if let Some(mut value) = map.remove("config") {
                if kind == VisualKind::Spectrum
                    && let Some(config) = value.as_object_mut()
                    && config.remove("show_peak_label") == Some(Value::Bool(true))
                {
                    config.entry("peak_label").or_insert("docked".into());
                }
                let scope = format!("{scope}.config");
                out.config = VisualConfig::from_value_lossy(kind, value, &scope);
            }
        })
    }
}

macro_rules! visual_configs {
    ($($variant:ident($settings:ident)),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Serialize)]
        #[serde(untagged)]
        pub enum VisualConfig {
            $($variant($settings)),*
        }

        impl VisualConfig {
            pub(crate) fn kind(&self) -> VisualKind {
                match self { $(Self::$variant(_) => VisualKind::$variant),* }
            }

            pub(crate) fn default_for(kind: VisualKind) -> Self {
                match kind { $(VisualKind::$variant => Self::$variant($settings::default())),* }
            }

            fn from_value_lossy(kind: VisualKind, value: Value, scope: &str) -> Self {
                match kind {
                    $(VisualKind::$variant => {
                        Self::$variant(lossy::settings(value, scope, $settings::read_fields))
                    })*
                }
            }

        }
    };
}

visual_configs! {
    Loudness(LoudnessSettings),
    Oscilloscope(OscilloscopeSettings),
    Waveform(WaveformSettings),
    Spectrogram(SpectrogramSettings),
    Spectrum(SpectrumSettings),
    Stereometer(StereometerSettings),
}

macro_rules! visual_settings {
    ($name:ident from $config_ty:ty {
        $($field:ident: $ty:ty),* $(,)?
    } extra {
        $($extra:ident: $extra_ty:ty = $default:expr),* $(,)?
    }) => {
        visual_settings!($name {
            $($field: $ty = <$config_ty>::default().$field,)*
            $($extra: $extra_ty = $default,)*
        });
        impl $name {
            pub fn apply_to(&self, cfg: &mut $config_ty) { $(cfg.$field = self.$field;)* }
        }
    };
    ($name:ident { $($field:ident: $ty:ty = $default:expr),* $(,)? }) => {
        lossy::settings_struct! {
            #[derive(Debug, Clone, Copy, PartialEq, Serialize)]
            pub struct $name {
                $(pub $field: $ty = $default,)*
            }
        }
    };
}

visual_settings!(OscilloscopeSettings from OscilloscopeConfig {
    segment_duration: Finite, trigger_mode: TriggerMode, trigger_source: Channel,
    channel_1: Channel, channel_2: Channel,
    bands: bool, crossover_low: Finite, crossover_high: Finite,
    bass_window: Seconds, mid_window: Seconds, band_gain: bool,
    // Classic (0.1), Calm (CalmScope) or Segments (BandScope): docs/design/desk-deltas.md.
    style: ScopeStyle,
} extra {
    persistence_time_constant: Seconds = Seconds::must(0.0),
    stacked: bool = false,
    // 3-band mode's lanes: stacked bass/mid/treble, or overlaid translucent traces.
    band_layout: BandLayout = BandLayout::default(),
    // Phosphor: how long earlier bass and mid traces glow on under the current one; 0 is off.
    phosphor: Seconds = Seconds::must(0.1),
    // The trace's stroke in logical pixels.
    line_width: Finite = Finite::must(1.0),
    // A crust shadow under the trace, so it reads over a bright light (docs/design/desk-deltas.md).
    keyline: bool = false,
});

visual_settings!(WaveformSettings from WaveformConfig {
    scroll_speed: ScrollSpeed,
} extra {
    band_db_floor: NegativeDb = NegativeDb::must(DEFAULT_BAND_DB_FLOOR),
    channel_1: Channel = Channel::Mid,
    channel_2: Channel = Channel::None,
    color_mode: WaveformColorMode = WaveformColorMode::default(),
    history_mode: WaveformHistoryMode = WaveformHistoryMode::default(),
    looping: bool = false,
});

impl WaveformSettings {
    pub(crate) fn bands(&self) -> WaveformBands {
        if self.history_mode != WaveformHistoryMode::Off {
            WaveformBands::History
        } else if self.color_mode == WaveformColorMode::Frequency {
            WaveformBands::Colors
        } else {
            WaveformBands::Off
        }
    }
}

visual_settings!(SpectrumSettings from SpectrumConfig {
    fft_size: FftSize, hop_size: NonZeroUsize, window: WindowKind, averaging: AveragingMode,
    source: Channel, secondary_source: Channel, floor_db: NegativeDb, tilt_db: Finite,
} extra {
    frequency_scale: FrequencyScale = FrequencyScale::Logarithmic,
    reverse_frequency: bool = false, rotation: i8 = 0, show_grid: bool = true,
    // A crust shadow under the line, so it reads over a bright light (docs/design/desk-deltas.md).
    keyline: bool = false,
    peak_label: PeakLabelMode = PeakLabelMode::default(),
    display_mode: SpectrumDisplayMode = SpectrumDisplayMode::default(),
    weighting_mode: SpectrumWeightingMode = SpectrumWeightingMode::default(),
    secondary_weighting_mode: SpectrumWeightingMode = SpectrumWeightingMode::default(),
    bar_count: usize = 64,
    bar_gap: BarGap = BarGap::must(0.16),
    smooth_points: usize = 100,
    // Smooth mode's ballistics, on linear power: the time constants with which a band rises
    // toward a louder frame and decays toward a quieter one (220 ms falls about 20 dB/s).
    // 0 draws every frame as measured.
    smooth_rise: Seconds = Seconds::must(0.0),
    smooth_fall: Seconds = Seconds::must(0.0),
    // Smooth mode: spreads each band over one critical bandwidth (wide in the bass, narrow in
    // the treble), so the few FFT bins under a bass band stop flickering on their own.
    band_smoothing: bool = false,
    // Smooth mode: a band whose level keeps rising sharply (a wobble, a roll) falls fast, so the
    // line follows it; a steady band keeps `smooth_fall`.
    adaptive_fall: bool = false,
    // Displayed frequency range. A maximum at or below the minimum means up to Nyquist.
    min_frequency: Finite = Finite::must(DISPLAY_MIN_HZ),
    max_frequency: Finite = Finite::must(0.0),
    // Easy Effects' automatic level range: the scale follows the loudest and the quieter bands
    // between `floor_db` and 0 dB, never narrower than `auto_range_span_db`.
    auto_range: bool = false,
    auto_range_span_db: Finite = Finite::must(30.0),
    // The main line's stroke in logical pixels.
    line_width: Finite = Finite::must(1.0),
    // The line's last few seconds rise into the sky above it as soft light (line modes).
    afterglow: bool = false,
    // MelodyThread: the melody's pitch drips off the line as a thin lavender thread.
    melody_thread: bool = false,
    // The line in the scope's three band colours: peach under 250 Hz, pink to 4 kHz, mauve above.
    band_colours: bool = false,
});

visual_settings!(SpectrogramSettings from SpectrogramConfig {
    fft_size: FftSize, hop_size: NonZeroUsize, window: WindowKind, use_reassignment: bool,
    zero_padding_factor: usize, source: Channel,
} extra {
    frequency_scale: FrequencyScale = FrequencyScale::default(),
    floor_db: NegativeDb = NegativeDb::must(-120.0),
    tilt_db: Finite = Finite::must(4.5),
    piano_roll_overlay: PianoRollOverlay = PianoRollOverlay::default(),
    rotation: i8 = 0,
    looping: bool = false,
});

visual_settings!(StereometerSettings from StereometerConfig {
    segment_duration: Finite, target_sample_count: usize, correlation_window: Seconds,
} extra {
    dot_radius: DotRadius = DotRadius::must(1.0),
    mode: StereometerMode = StereometerMode::default(),
    scale: StereometerScale = StereometerScale::default(),
    rotation: EighthTurns = EighthTurns::must(-1), flip: bool = true, unipolar: bool = true,
    correlation_meter: CorrelationMeterMode = CorrelationMeterMode::default(),
    correlation_meter_side: CorrelationMeterSide = CorrelationMeterSide::default(),
    // StereoField: each band's dots in its own colour with a short trail, and the half-disc's
    // rim as the loudness and correlation meter in place of the bar. Off is 0.1.
    field: bool = false,
    // Takens (with the field): while the source is mono, the bass drawn as its delay embedding.
    takens: Takens = Takens::Off,
});

impl StereometerSettings {
    pub(crate) fn bands(&self) -> StereometerBands {
        if self.field || self.mode == StereometerMode::DotCloudBands {
            StereometerBands::Points
        } else if self.correlation_meter == CorrelationMeterMode::MultiBand {
            StereometerBands::Correlations
        } else {
            StereometerBands::Off
        }
    }
}

visual_settings!(LoudnessSettings {
    left_mode: MeterMode = MeterMode::TruePeak,
    right_mode: MeterMode = MeterMode::LufsShortTerm,
});

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn load(value: Value) -> VisualSettings {
        lossy::settings(value, "visuals", VisualSettings::read_fields)
    }

    #[test]
    fn stereometer_field_is_off_by_default_and_persists() {
        let stereometer = |settings: &VisualSettings| {
            let VisualConfig::Stereometer(config) = settings.config(VisualKind::Stereometer) else {
                panic!("expected stereometer settings");
            };
            config
        };
        let mut settings = load(json!({"modules": {"stereometer": {"enabled": true}}}));
        let config = stereometer(&settings);
        assert!(!config.field);
        settings.set_config(VisualConfig::Stereometer(StereometerSettings {
            field: true,
            mode: StereometerMode::DotCloud,
            correlation_meter: CorrelationMeterMode::SingleBand,
            ..config
        }));
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(saved["modules"]["stereometer"]["config"]["field"], true);
        let loaded = stereometer(&load(saved));
        assert!(loaded.field);
        // The field splits its own bands, whatever the mode and meter.
        assert_eq!(loaded.bands(), StereometerBands::Points);
    }

    #[test]
    fn saving_writes_canonical_typed_settings() {
        let mut settings = load(json!({"modules": {
            "spectrum": {"enabled": true, "config": {
                "fft_size": 2048, "floor_db": "quiet", "future_option": 42
            }},
            "waveform": {"enabled": true, "config": false},
            "spectrogram": {"enabled": true, "config": {"source": "side"}}
        }}));
        assert_eq!(
            settings.config(VisualKind::Waveform),
            VisualConfig::Waveform(WaveformSettings::default())
        );
        assert!(settings.is_enabled(VisualKind::Waveform));
        settings.set_enabled(VisualKind::Spectrum, false);
        settings.set_enabled(VisualKind::Loudness, true);
        settings.set_config(VisualConfig::Waveform(WaveformSettings {
            scroll_speed: ScrollSpeed::must(72.0),
            ..Default::default()
        }));
        let saved = serde_json::to_value(&settings).unwrap();
        let modules = &saved["modules"];
        assert_eq!(modules["spectrum"]["enabled"], false);
        assert_eq!(modules["spectrum"]["config"]["fft_size"], 2048);
        assert_eq!(
            modules["spectrum"]["config"]["floor_db"],
            SpectrumSettings::default().floor_db.get()
        );
        assert!(modules["spectrum"]["config"].get("future_option").is_none());
        assert_eq!(modules["spectrogram"]["config"]["source"], "side");
        assert_eq!(modules["waveform"]["enabled"], true);
        assert_eq!(modules["waveform"]["config"]["scroll_speed"], 72.0);
        assert_eq!(modules["loudness"]["enabled"], true);
        assert_eq!(modules["loudness"]["config"]["left_mode"], "true_peak");
        assert_eq!(modules["spectrum"]["config"]["rotation"], 0);
        let loaded = load(saved.clone());
        assert_eq!(serde_json::to_value(loaded).unwrap(), saved);

        for (config, expected) in [
            (json!({"show_peak_label": true}), PeakLabelMode::Docked),
            (
                json!({"show_peak_label": true, "peak_label": "follow"}),
                PeakLabelMode::Follow,
            ),
        ] {
            let settings = load(json!({"modules": {"spectrum": {"config": config}}}));
            let VisualConfig::Spectrum(config) = settings.config(VisualKind::Spectrum) else {
                panic!("expected spectrum settings");
            };
            assert_eq!(config.peak_label, expected);
        }

        for (rotation, expected) in [(json!(-2), -2), (json!(1.5), 0), (json!(300), 0)] {
            let settings = load(json!({"modules": {
                "spectrum": {"enabled": true, "config": {"rotation": rotation, "fft_size": 2048}}
            }}));
            let VisualConfig::Spectrum(config) = settings.config(VisualKind::Spectrum) else {
                panic!("expected spectrum settings");
            };
            assert_eq!((config.rotation, config.fft_size.get()), (expected, 2048));
        }
    }
}
