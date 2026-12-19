// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler
//! Analyses a recording with kinda-mid's own DSP, one record per video frame, for the desk-mode
//! prototypes (proto/desk/). The audio comes in as raw interleaved stereo f32, for example:
//!
//!     ffmpeg -i SONG -ss 88 -t 20 -ac 2 -ar 48000 -f f32le excerpt.pcm
//!     cargo run --release --example analyze -- excerpt.pcm out/excerpt [--fps 60] [--settings DIR]
//!
//! It writes out/excerpt.f32 (the records) and out/excerpt.json (their layout and constants).

use kinda_mid::analysis::{Options, analyze};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (mut positional, mut fps, mut settings, mut rate) = (Vec::new(), 60u32, None, 48_000u32);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--fps" => fps = args.next().and_then(|v| v.parse().ok()).unwrap_or(fps),
            "--rate" => rate = args.next().and_then(|v| v.parse().ok()).unwrap_or(rate),
            "--settings" => settings = args.next().map(PathBuf::from),
            _ => positional.push(PathBuf::from(arg)),
        }
    }
    let [input, stem] = positional.as_slice() else {
        eprintln!("usage: analyze INPUT.f32 OUT_STEM [--fps 60] [--rate 48000] [--settings DIR]");
        return ExitCode::FAILURE;
    };
    if stem.with_extension("f32") == *input {
        eprintln!("{}: the output would overwrite the input", input.display());
        return ExitCode::FAILURE;
    }
    let bytes = match std::fs::read(input) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("{}: {err}", input.display());
            return ExitCode::FAILURE;
        }
    };
    let samples: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| f32::from_le_bytes(b))
        .collect();
    let options = Options {
        fps,
        settings_dir: settings.as_deref(),
        crossovers: (200.0, 4000.0),
    };
    let analysis = analyze(&samples, rate, &options);
    if let Some(parent) = stem.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(err) = analysis.write(stem) {
        eprintln!("{}: {err}", stem.display());
        return ExitCode::FAILURE;
    }
    let frames = analysis.records.len() / analysis.record_len;
    let onsets = analysis.header["onsets"].as_array().map_or(0, Vec::len);
    println!(
        "{frames} frames at {fps} fps, {} floats each, {onsets} onsets",
        analysis.record_len
    );
    ExitCode::SUCCESS
}
