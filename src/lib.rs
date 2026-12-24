// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo
// Copyright (C) 2026 Tyler

//! kinda-mid as a library, so tools in this repository can build on it; `run` starts the app.

#[cfg(feature = "beats")]
mod beats;
mod domain;
mod dsp;
mod infra;
mod macros;
mod meter;
mod persistence;
mod ui;
mod util;
mod visuals;

/// Offline analysis with the app's own DSP, for the repository's tools.
pub use visuals::analysis;

use infra::AudioBackend;
use persistence::settings::SettingsHandle;
use std::{cell::RefCell, process::ExitCode, rc::Rc};
use tracing::{error, info};
use tracing_subscriber::{EnvFilter, fmt};
use ui::UiConfig;

/// `kinda-mid --beats-check [MODEL]`: whether this binary finds ONNX Runtime and Dawn, and, given
/// a model, opens a WebGPU session on it. Prints what it found; exits 0 if it all worked, 1 if
/// not, 2 in a build without beat tracking. Packaging checks run it on the packaged binary.
pub fn beats_check(model: Option<std::path::PathBuf>) -> ExitCode {
    #[cfg(feature = "beats")]
    {
        match beats::check(model.as_deref()) {
            Ok(found) => {
                println!("beats: {found}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("beats: {error}");
                ExitCode::FAILURE
            }
        }
    }
    #[cfg(not(feature = "beats"))]
    {
        let _ = model;
        eprintln!("beats: this build has no beat tracking (Cargo feature `beats`)");
        ExitCode::from(2)
    }
}

/// Starts kinda-mid: capture, settings and the window, until the window closes.
pub fn run() -> ExitCode {
    let env_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("kinda_mid=info"));
    if let Err(err) = fmt()
        .with_env_filter(env_filter)
        .with_target(false)
        .compact()
        .try_init()
    {
        eprintln!("[telemetry] failed to initialise tracing subscriber: {err}");
    }
    info!("kinda-mid starting up");

    let settings_handle = SettingsHandle::load_and_watch();
    let capture_config = settings_handle.borrow().data.capture_config();
    let (mut backend, capture, audio) = match AudioBackend::start(capture_config) {
        Ok(backend) => backend,
        Err(err) => {
            error!("[capture] failed to start the audio backend: {err}");
            return ExitCode::FAILURE;
        }
    };
    let ui_config = UiConfig {
        capture,
        audio: Rc::new(RefCell::new(Some(audio))),
        settings_handle: settings_handle.clone(),
    };
    let exit_code = match ui::run(ui_config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            error!("[ui] failed: {err}");
            ExitCode::FAILURE
        }
    };
    settings_handle.flush();
    backend.shutdown();
    exit_code
}
