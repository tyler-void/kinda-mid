// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo
use super::{document::Stored, lossy, theme::ThemeName, visuals::VisualSettings};
use crate::domain::routing::{CaptureConfig, CaptureMode, StreamIdentity};
use serde::Serialize;
use serde_json::{Map, Value};
use std::{collections::BTreeSet, sync::Arc, time::Duration};

const MAIN_WINDOW_DEFAULT_WIDTH: u32 = 1200;
const MAIN_WINDOW_DEFAULT_HEIGHT: u32 = 520;

const BAR_DEFAULT_HEIGHT: u32 = 100;

crate::macros::bounded! {
    pub struct BarHeight(u32) in 24..=800;
}

pub fn clamp_bar_height(height: u32) -> BarHeight {
    BarHeight::must(height.clamp(BarHeight::MIN, BarHeight::MAX))
}

crate::macros::bounded! {
    /// The spectrum's share of the window height in the stacked layout, in percent.
    pub struct SpectrumShare(u32) in 20..=85;
}

crate::macros::bounded! {
    /// How long after a beat is captured the backdrop swells on it (ms): the time the sound
    /// takes to be heard (Bluetooth adds a lot), less the display's own delay.
    pub struct BeatOffset(i32) in -200..=500;
}

// Row: every visual side by side (upstream). Stacked: the spectrum spans the top and the
// other visuals share the row beneath it.
// Plain: the theme's background. Halo: drifting lights that swell with the bass, under grain.
// Lava: the same colours as rising and sinking metaballs that merge on the beat.
crate::macros::choice_enum!(#[derive(Default)] pub enum Backdrop { #[default] Plain => "Plain", Halo => "Halo", Lava => "Lava lamp" });

// How the lit backdrop shows the treble: 0.1's 1-px glints, or soft sparks placed by the
// treble's pan (PannedSparks, docs/design/desk-deltas.md).
crate::macros::choice_enum!(#[derive(Default)] pub enum Sparks { #[default] Glints => "Glints", Soft => "Soft" });

crate::macros::choice_enum!(#[derive(Default)] pub enum WindowLayout { #[default] Row => "Row", Stacked => "Stacked", Open => "Open floor" });

const DEFAULT_SPECTRUM_SHARE: u32 = 60;

// Written only when changed, so settings files from upstream builds stay as they were.
fn is_row(layout: &WindowLayout) -> bool {
    *layout == WindowLayout::Row
}

fn is_plain(backdrop: &Backdrop) -> bool {
    *backdrop == Backdrop::Plain
}

fn is_glints(sparks: &Sparks) -> bool {
    *sparks == Sparks::Glints
}

fn is_no_offset(offset: &BeatOffset) -> bool {
    offset.get() == 0
}

fn is_default_share(share: &SpectrumShare) -> bool {
    share.get() == DEFAULT_SPECTRUM_SHARE
}

crate::macros::choice_enum!(#[derive(Default)] pub enum BarAlignment { Top => "Top", #[default] Bottom => "Bottom" });
crate::macros::choice_enum!(#[derive(Default)] pub enum VisualFrameRate {
    Fps30 => "30 FPS",
    Fps60 => "60 FPS",
    Fps120 => "120 FPS",
    #[default] Display => "Match display",
});

impl VisualFrameRate {
    pub const fn interval(self) -> Option<Duration> {
        let fps = match self {
            Self::Fps30 => 30,
            Self::Fps60 => 60,
            Self::Fps120 => 120,
            Self::Display => return None,
        };
        Some(Duration::from_nanos(1_000_000_000_u64.div_ceil(fps)))
    }
}

lossy::settings_struct! {
    #[derive(Debug, Clone, Copy, PartialEq, Serialize)]
    pub struct MainWindowSettings {
        pub width: u32 = MAIN_WINDOW_DEFAULT_WIDTH,
        pub height: u32 = MAIN_WINDOW_DEFAULT_HEIGHT,
        #[serde(skip_serializing_if = "is_row")]
        pub layout: WindowLayout = WindowLayout::Row,
        #[serde(skip_serializing_if = "is_default_share")]
        pub spectrum_share: SpectrumShare = SpectrumShare::must(DEFAULT_SPECTRUM_SHARE),
        #[serde(skip_serializing_if = "is_plain")]
        pub backdrop: Backdrop = Backdrop::Plain,
        #[serde(skip_serializing_if = "is_glints")]
        pub sparks: Sparks = Sparks::Glints,
        // Chord colours: a lit backdrop takes the colours of the chord being played.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        pub chroma: bool = false,
        // Beat tracking (builds with the `beats` feature): a lit backdrop swells on the beats.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        pub beats: bool = false,
        #[serde(skip_serializing_if = "is_no_offset")]
        pub beat_offset_ms: BeatOffset = BeatOffset::must(0),
    }
}

lossy::settings_struct! {
    #[derive(Debug, Clone, PartialEq, Serialize)]
    pub struct BarSettings {
        pub enabled: bool = true,
        pub alignment: BarAlignment = BarAlignment::default(),
        pub height: BarHeight = BarHeight::must(BAR_DEFAULT_HEIGHT),
        #[serde(skip_serializing_if = "Option::is_none")]
        pub monitor: Option<String> = None,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct UiSettings {
    pub visuals: VisualSettings,
    pub visual_frame_rate: VisualFrameRate,
    pub decorations: bool,
    pub main_window: MainWindowSettings,
    pub bar: BarSettings,
    pub capture_mode: CaptureMode,
    pub last_device_name: Option<Arc<str>>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub disabled_streams: BTreeSet<StreamIdentity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemeName>,
}

impl UiSettings {
    pub(crate) fn capture_config(&self) -> CaptureConfig {
        CaptureConfig {
            mode: self.capture_mode,
            device: self.last_device_name.clone(),
            disabled_streams: self.disabled_streams.clone(),
        }
    }
}

impl Stored for UiSettings {
    const SCOPE: &'static str = "settings";

    fn read_fields(map: &mut Map<String, Value>, out: &mut Self, scope: &str) {
        let (window, bar) = (&mut out.main_window, &mut out.bar);
        lossy::nested(
            map,
            "visuals",
            &mut out.visuals,
            scope,
            VisualSettings::read_fields,
        );
        lossy::nested(
            map,
            "main_window",
            window,
            scope,
            MainWindowSettings::read_fields,
        );
        lossy::nested(map, "bar", bar, scope, BarSettings::read_fields);
        out.bar.monitor.take_if(|name| name.is_empty());
        lossy::fields!(map, out, scope;
            visual_frame_rate, decorations, capture_mode, last_device_name,
            disabled_streams
        );
        out.last_device_name.take_if(|name| name.is_empty());
        let mut theme: Option<String> = None;
        lossy::field(map, "theme", &mut theme, scope);
        out.theme = theme.as_deref().and_then(ThemeName::new);
    }
}

#[cfg(test)]
mod tests {
    use super::super::visuals::{PopoutWindowSettings, SpectrumSettings, VisualConfig};
    use super::*;
    use crate::{domain::visuals::VisualKind, visuals::spectrum::processor::AveragingMode};
    use std::assert_matches;

    fn load(value: Value) -> UiSettings {
        lossy::settings(value, UiSettings::SCOPE, UiSettings::read_fields)
    }

    #[test]
    fn beat_tracking_is_off_until_asked_for_and_its_offset_is_bounded() {
        let defaults = load(serde_json::json!({})).main_window;
        assert!(!defaults.beats && defaults.beat_offset_ms.get() == 0);
        let written = serde_json::to_value(defaults).unwrap();
        assert!(written.get("beats").is_none() && written.get("beat_offset_ms").is_none());
        let on = serde_json::json!({"main_window": {"beats": true, "beat_offset_ms": 180}});
        let on = load(on).main_window;
        assert!(on.beats && on.beat_offset_ms.get() == 180);
        let wild = load(serde_json::json!({"main_window": {"beat_offset_ms": 2_000}}));
        assert_eq!(wild.main_window.beat_offset_ms.get(), 0);
    }

    #[test]
    fn window_layout_loads_with_a_bounded_spectrum_share() {
        let defaults = load(serde_json::json!({})).main_window;
        assert_eq!(defaults.layout, WindowLayout::Row);
        assert_eq!(defaults.spectrum_share.get(), 60);
        let stacked = load(serde_json::json!({
            "main_window": {"width": 1700, "layout": "stacked", "spectrum_share": 55}
        }))
        .main_window;
        assert_eq!(
            (stacked.width, stacked.layout, stacked.spectrum_share.get()),
            (1700, WindowLayout::Stacked, 55)
        );
        // Out of range is dropped to the default, not clamped into a surprise.
        let wild = load(serde_json::json!({"main_window": {"spectrum_share": 99}})).main_window;
        assert_eq!(wild.spectrum_share.get(), 60);
    }

    #[test]
    fn chord_colours_are_off_by_default_and_written_only_when_on() {
        let defaults = load(serde_json::json!({})).main_window;
        assert!(!defaults.chroma);
        let written = serde_json::to_value(defaults).unwrap();
        assert!(written.get("chroma").is_none(), "{written}");
        let on = load(serde_json::json!({"main_window": {"backdrop": "halo", "chroma": true}}));
        assert!(on.main_window.chroma);
        assert_eq!(
            serde_json::to_value(on.main_window).unwrap()["chroma"],
            true
        );
    }

    #[test]
    fn visual_frame_rate_defaults_to_display_and_preserves_fixed_rates() {
        let default = UiSettings::from_json_lossy(b"{}")
            .unwrap()
            .visual_frame_rate;
        assert_eq!(default, VisualFrameRate::Display);
        assert_eq!(default.interval(), None);
        for (saved, expected, nanos) in [
            ("fps30", VisualFrameRate::Fps30, 33_333_334),
            ("fps60", VisualFrameRate::Fps60, 16_666_667),
            ("fps120", VisualFrameRate::Fps120, 8_333_334),
        ] {
            let settings = load(serde_json::json!({
                "visual_frame_rate": saved,
            }));
            assert_eq!(settings.visual_frame_rate, expected);
            assert_eq!(expected.interval(), Some(Duration::from_nanos(nanos)));
        }
    }

    #[test]
    fn persisted_json_formats_are_stable() {
        let mut settings = UiSettings::default();
        settings.visuals.popouts.insert(
            VisualKind::Spectrum,
            PopoutWindowSettings {
                width: 640,
                height: 360,
                popped_out: true,
            },
        );
        settings.visuals.popouts.insert(
            VisualKind::Waveform,
            PopoutWindowSettings {
                width: 320,
                height: 200,
                popped_out: false,
            },
        );
        settings
            .disabled_streams
            .insert(StreamIdentity("app.id".into()));
        settings.last_device_name = Some("device.name".into());

        let value = serde_json::to_value(&settings).unwrap();
        assert!(value["bar"].get("monitor").is_none());
        let popouts = &value["visuals"]["popouts"];
        assert!(popouts["spectrum"].get("popped_out").is_none());
        assert_eq!(popouts["waveform"]["popped_out"], false);
        assert_eq!(value["disabled_streams"], serde_json::json!(["app.id"]));
        assert_eq!(value["last_device_name"], "device.name");
        assert_eq!(
            settings.capture_config().device.as_deref(),
            Some("device.name")
        );
        let unnamed = load(serde_json::json!({ "last_device_name": "" }));
        assert!(unnamed.capture_config().device.is_none());
    }

    #[test]
    fn lossy_value_ignores_invalid_fields_at_their_scope() {
        assert_eq!(
            serde_json::to_value(UiSettings::from_json_lossy(b"{}").unwrap()).unwrap(),
            serde_json::to_value(UiSettings::default()).unwrap()
        );

        let settings = load(serde_json::json!({
            "decorations": true,
            "background_color": "#a\u{00e9}",
            "visual_frame_rate": "not_a_rate",
            "capture_mode": "not_a_mode",
            "main_window": {
                "width": 640,
                "height": "tall",
            },
            "bar": {
                "enabled": false,
                "alignment": "top",
                "height": 5000,
                "monitor": "HDMI-A-1",
            },
            "visuals": {
                "modules": {
                    "spectrum": {
                        "enabled": true,
                        "config": {
                            "fft_size": 2048,
                            "hop_size": 0,
                            "floor_db": "quiet",
                            "show_grid": false,
                            "bar_gap": 1e100,
                            "averaging": {"mode": "peak_hold", "decay_per_second": 1e100},
                        },
                    },
                    "made_up": { "enabled": true },
                },
                "order": ["spectrum", "made_up", 4],
                "width_basis": {
                    "spectrum": 320.0,
                    "waveform": "wide",
                    "loudness": -1.0,
                    "made_up": 1.0,
                },
                "popouts": {
                    "spectrum": { "width": 640, "height": "tall" },
                    "oscilloscope": { "width": 300, "height": 200, "popped_out": false },
                    "waveform": "wide",
                    "made_up": { "width": 300, "height": 200 }
                },
            },
        }));

        assert!(settings.decorations);
        assert_eq!(settings.visual_frame_rate, VisualFrameRate::Display);
        assert_eq!(settings.capture_mode, CaptureMode::default());
        assert_eq!(settings.main_window.width, 640);
        assert_eq!(settings.main_window.height, MAIN_WINDOW_DEFAULT_HEIGHT);
        assert!(!settings.bar.enabled);
        assert_eq!(settings.bar.alignment, BarAlignment::Top);
        assert_eq!(settings.bar.height.get(), BAR_DEFAULT_HEIGHT);
        assert_eq!(settings.bar.monitor.as_deref(), Some("HDMI-A-1"));
        let empty_monitor = UiSettings::from_json_lossy(br#"{"bar":{"monitor":""}}"#).unwrap();
        assert!(empty_monitor.bar.monitor.is_none());

        assert_eq!(settings.visuals.order, vec![VisualKind::Spectrum]);
        assert_eq!(settings.visuals.width_basis.len(), 1);
        assert_eq!(
            settings.visuals.width_basis[&VisualKind::Spectrum].get(),
            320.0
        );
        let popouts = &settings.visuals.popouts;
        assert_eq!(popouts.len(), 2);
        assert_eq!(popouts[&VisualKind::Spectrum].width, 640);
        assert_eq!(popouts[&VisualKind::Spectrum].height, 0);
        assert!(popouts[&VisualKind::Spectrum].popped_out);
        assert_eq!(popouts[&VisualKind::Oscilloscope].width, 300);
        assert!(!popouts[&VisualKind::Oscilloscope].popped_out);

        let saved = serde_json::to_value(&settings.visuals).unwrap();
        assert_eq!(saved["modules"].as_object().unwrap().len(), 1);
        assert!(settings.visuals.is_enabled(VisualKind::Spectrum));
        let VisualConfig::Spectrum(spectrum) = settings.visuals.config(VisualKind::Spectrum) else {
            panic!("expected spectrum settings");
        };
        assert_eq!(
            (
                spectrum.fft_size.get(),
                spectrum.floor_db,
                spectrum.show_grid
            ),
            (2048, SpectrumSettings::default().floor_db, false)
        );
        assert_eq!(spectrum.hop_size, SpectrumSettings::default().hop_size);
        assert_eq!(spectrum.bar_gap, SpectrumSettings::default().bar_gap);
        assert_matches!(spectrum.averaging, AveragingMode::None);
    }
}
