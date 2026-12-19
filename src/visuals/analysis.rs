// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler
//! Offline analysis of a recording with the app's own DSP, one record per video frame, so a
//! prototype drawn in a browser reads the same numbers the app draws from. The spectrum's
//! processor and state, the backdrop's envelopes and mouth, the onsets and the stereo placement
//! all run here as they do live; only the clock is synthetic.

use super::Configurable;
use super::envelopes::{ATTACK_S, ONSET_RELEASE_S, RELEASE_S};
use super::halo::HaloState;
use super::onset::{Onset, OnsetDetector};
use super::spectrum::processor::SpectrumProcessor;
use super::spectrum::state::{MID_DETAIL, SpectrumState};
use super::stereo_bands::{GATE_DBFS, StereoBands};
use crate::domain::visuals::VisualKind;
use crate::dsp::{AudioBlock, AudioFormat, SampleRate};
use crate::persistence::settings::{SettingsHandle, SpectrumSettings, VisualConfig};
use std::io::{self, Write};
use std::path::Path;

/// The most spectrum points one record holds; a frame with more is resampled to this many.
pub const MAX_POINTS: usize = 512;

/// What to analyse with.
pub struct Options<'a> {
    /// Video frames per second: one record each.
    pub fps: u32,
    /// A kinda-mid settings folder (the one holding settings.json); `None` uses the defaults.
    pub settings_dir: Option<&'a Path>,
    /// The crossovers for the stereo placement, as the oscilloscope's bands use (Hz).
    pub crossovers: (f32, f32),
}

/// The result: fixed-size f32 records, one per frame, and what they mean.
pub struct Analysis {
    pub header: serde_json::Value,
    pub record_len: usize,
    pub records: Vec<f32>,
}

// The record's layout: (name, floats), in order.
const FIELDS: &[(&str, usize)] = &[
    ("t", 1),
    ("db_range", 2),
    ("voices", 3),
    ("mid_detail", MID_DETAIL),
    ("halo_time", 1),
    ("halo_energy", 3),
    ("halo_mouth", 2),
    ("halo_strings", MID_DETAIL),
    ("onset", 1),
    ("pan", 3),
    ("width", 3),
    ("level_db", 3),
    ("points_len", 1),
    ("points", 2 * MAX_POINTS),
];

/// Runs the analysis over interleaved stereo `samples` at `sample_rate`.
///
/// Record `i` is the state a video frame at `i / fps` s shows: everything heard before that
/// moment has been processed, and the backdrop has advanced by 1/fps since the record before.
pub fn analyze(samples: &[f32], sample_rate: u32, options: &Options<'_>) -> Analysis {
    let spectrum_settings = load_spectrum_settings(options.settings_dir);
    let mut processor = SpectrumProcessor::new(Default::default());
    let mut config = processor.config();
    spectrum_settings.apply_to(&mut config);
    processor.update_config(config);
    let mut spectrum = SpectrumState::default();
    spectrum.update_view_settings(&spectrum_settings, processor.snapshot());
    let mut halo = HaloState::default();
    let rate = sample_rate as f32;
    let mut onsets_detector = OnsetDetector::new(rate);
    let mut stereo = StereoBands::new(rate, options.crossovers.0, options.crossovers.1);

    let frames_total = samples.len() / 2;
    let per_frame = f64::from(sample_rate) / f64::from(options.fps);
    let count = (frames_total as f64 / per_frame).floor() as usize;
    let dt = 1.0 / options.fps as f32;
    let record_len: usize = FIELDS.iter().map(|(_, n)| n).sum();
    let mut records = Vec::with_capacity(count * record_len);
    let mut onsets: Vec<Onset> = Vec::new();
    let mut snapshot_dts: Vec<f32> = Vec::new();

    let format = AudioFormat::fallback(2, SampleRate::must(sample_rate));
    let mut done = 0usize;
    for i in 0..count {
        let frame = halo.advance(
            if i == 0 { 0.0 } else { dt },
            spectrum.voices(),
            spectrum.mid_detail(),
        );
        let placement = stereo.frame(dt);
        let start = records.len();
        records.push(i as f32 * dt);
        records.extend(spectrum.db_range_for_analysis());
        records.extend(spectrum.voices());
        records.extend(spectrum.mid_detail());
        records.push(frame.time);
        records.extend(frame.energy);
        records.extend(frame.mouth);
        records.extend(frame.strings);
        records.push(onsets_detector.envelope());
        records.extend(placement.pan);
        records.extend(placement.width);
        records.extend(placement.level_db);
        let points = resample(spectrum.points_for_analysis(), MAX_POINTS);
        records.push(points.len() as f32);
        records.extend(points.iter().flatten());
        records.resize(start + record_len, 0.0);

        // Then the audio up to the next frame.
        let end = (((i + 1) as f64 * per_frame).round() as usize).min(frames_total);
        let block = &samples[done * 2..end * 2];
        done = end;
        let audio = AudioBlock::new(block, format);
        if let Some(snapshot) = processor.process_block(&audio) {
            snapshot_dts.push(snapshot.elapsed);
            spectrum.apply_snapshot(snapshot);
        }
        onsets_detector.process(
            block
                .as_chunks::<2>()
                .0
                .iter()
                .map(|lr| 0.5 * (lr[0] + lr[1])),
            &mut onsets,
        );
        for lr in block.as_chunks::<2>().0 {
            stereo.feed(lr[0], lr[1]);
        }
    }

    let mut offset = 0;
    let layout: serde_json::Map<String, serde_json::Value> = FIELDS
        .iter()
        .map(|&(name, len)| {
            let entry = serde_json::json!({"offset": offset, "len": len});
            offset += len;
            (name.to_owned(), entry)
        })
        .collect();
    let mean_snapshot_dt = snapshot_dts.iter().sum::<f32>() / snapshot_dts.len().max(1) as f32;
    let header = serde_json::json!({
        "format": "little-endian f32 records, one per video frame, record_len floats each",
        "fps": options.fps,
        "sample_rate": sample_rate,
        "frames": count,
        "record_len": record_len,
        "layout": layout,
        "frame_time": "record i shows the state at t = i / fps: all audio before t processed",
        "settings_dir": options.settings_dir.map(|dir| dir.display().to_string()),
        "spectrum": {
            "settings": serde_json::to_value(spectrum_settings).unwrap_or_default(),
            "points": "the drawn curve's points, x and y in 0..1 (y = 0 at the plot's floor), as the app builds them; resampled only above max_points",
            "max_points": MAX_POINTS,
            "snapshots": snapshot_dts.len(),
            "mean_snapshot_dt": mean_snapshot_dt,
            "note": "the spectrum state eases per snapshot on snapshot.elapsed (audio time, whole hops), as live; one snapshot per video frame here",
        },
        "envelopes": {"attack_s": ATTACK_S, "release_s": RELEASE_S, "onset_release_s": ONSET_RELEASE_S},
        "halo": "HaloState::advance(1/fps) per record, from the spectrum's voices and mid detail at that moment",
        "onset": OnsetDetector::describe(),
        "onset_latency_s": onsets_detector.latency_s(),
        "onsets": onsets.iter().map(|o| [o.at, o.strength]).collect::<Vec<_>>(),
        "stereo": {
            "crossovers_hz": [options.crossovers.0, options.crossovers.1],
            "pan": "(R - L) / (R + L) of band RMS, eased with the band's release",
            "width": "side / (mid + side) of band RMS, eased with the band's release",
            "gate_dbfs": GATE_DBFS,
            "gate": "below the gate a band's pan and width hold their last values",
        },
    });
    Analysis {
        header,
        record_len,
        records,
    }
}

impl Analysis {
    /// Writes `<stem>.f32` (the records) and `<stem>.json` (the header).
    pub fn write(&self, stem: &Path) -> io::Result<()> {
        let mut bytes = Vec::with_capacity(self.records.len() * 4);
        for value in &self.records {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        std::fs::write(stem.with_extension("f32"), bytes)?;
        let mut json = std::fs::File::create(stem.with_extension("json"))?;
        serde_json::to_writer_pretty(&mut json, &self.header)?;
        json.write_all(b"\n")
    }
}

fn load_spectrum_settings(dir: Option<&Path>) -> SpectrumSettings {
    let Some(dir) = dir else {
        return SpectrumSettings::default();
    };
    let handle = SettingsHandle::load_from(dir);
    let settings = handle.borrow();
    match settings.data.visuals.config(VisualKind::Spectrum) {
        VisualConfig::Spectrum(spectrum) => spectrum,
        _ => SpectrumSettings::default(),
    }
}

// At most `max` points, picked evenly along the curve.
fn resample(points: &[[f32; 2]], max: usize) -> Vec<[f32; 2]> {
    if points.len() <= max {
        return points.to_vec();
    }
    (0..max)
        .map(|k| points[k * (points.len() - 1) / (max - 1)])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_gives_one_record_per_frame_with_its_level_in_the_mids_and_centred() {
        let rate = 48_000u32;
        let samples: Vec<f32> = (0..rate as usize * 2)
            .flat_map(|i| {
                let x = 0.3 * (std::f32::consts::TAU * 1000.0 * i as f32 / rate as f32).sin();
                [x, x]
            })
            .collect();
        let options = Options {
            fps: 60,
            settings_dir: None,
            crossovers: (200.0, 4000.0),
        };
        let analysis = analyze(&samples, rate, &options);
        assert_eq!(analysis.records.len(), 120 * analysis.record_len);
        let last = &analysis.records[119 * analysis.record_len..];
        let field = |name: &str| {
            let offset: usize = FIELDS
                .iter()
                .take_while(|(n, _)| *n != name)
                .map(|(_, len)| len)
                .sum();
            &last[offset..]
        };
        assert!((field("t")[0] - 119.0 / 60.0).abs() < 1e-5);
        // Voices are measured against their own recent average, as live: a held tone rises and
        // then fades, so look at its peak.
        let voices_at: usize = FIELDS
            .iter()
            .take_while(|(n, _)| *n != "voices")
            .map(|(_, len)| len)
            .sum();
        let mids_peak = analysis
            .records
            .chunks(analysis.record_len)
            .map(|record| record[voices_at + 1])
            .fold(0.0, f32::max);
        assert!(mids_peak > 0.3, "mids peak {mids_peak}");
        assert!(field("pan")[1].abs() < 0.01 && field("width")[1] < 0.01);
        assert!(field("points_len")[0] > 10.0, "{}", field("points_len")[0]);
        assert!((field("halo_time")[0] - 119.0 / 60.0).abs() < 1e-3);
    }
}
