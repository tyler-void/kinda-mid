// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler

//! Live Zero itself: the file (downloaded once and checked, never shipped or committed), the
//! WebGPU session, and the sliding window it looks through.

use super::mel::{MELS, MelFrame};
use hmac_sha256::Hash;
use ort::session::Session;
use ort::value::TensorRef;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Live Zero with a 256-frame window (tools/beat-export/export.py and shorter.py). Beat This! is
/// MIT, weights included; the release carries its licence.
const URL: &str =
    "https://github.com/tyler-void/kinda-mid/releases/download/beats-model-1/live_zero_256.onnx";
const FILE: &str = "live_zero_256.onnx";
const SHA256: &str = "898a6fdc5bfbadbd67dfd148f16c748b72ef6df318814956c6842fecdb5b09f9";
const MAX_BYTES: u64 = 32 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

/// Frames the model sees at once, the last three always empty: it was trained to tolerate beats
/// marked up to three frames off, and reads that far ahead of what it is asked.
const WINDOW: usize = 256;
const EMPTY: usize = 3;
/// Frames of audio in the window.
pub(super) const REAL: usize = WINDOW - EMPTY;

fn sha256(bytes: &[u8]) -> String {
    Hash::hash(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Where the model is kept: the user's data folder, since it can always be fetched again.
fn path() -> Option<PathBuf> {
    let absolute = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
    };
    let base = if cfg!(windows) {
        absolute("LOCALAPPDATA")
    } else {
        absolute("XDG_DATA_HOME")
            .or_else(|| std::env::home_dir().map(|home| home.join(".local/share")))
    };
    base.map(|base| base.join("kinda-mid").join("models").join(FILE))
}

/// The model's bytes, checked: from the data folder, or fetched into it (`downloading` is called
/// first).
pub(super) fn fetch(downloading: impl FnOnce()) -> Result<Vec<u8>, String> {
    let path = path().ok_or("no data folder to keep the model in")?;
    if let Ok(bytes) = std::fs::read(&path) {
        if sha256(&bytes) == SHA256 {
            return Ok(bytes);
        }
        tracing::warn!("[beats] {} is not the expected model", path.display());
    }
    downloading();
    tracing::info!("[beats] downloading the model from {URL}");
    let bytes = download().map_err(|error| format!("downloading the model: {error}"))?;
    let found = sha256(&bytes);
    if found != SHA256 {
        return Err(format!(
            "the downloaded model has sha256 {found}, not {SHA256}"
        ));
    }
    if let Err(error) = save(&path, &bytes) {
        // It still works for this run.
        tracing::warn!("[beats] could not keep {}: {error}", path.display());
    }
    Ok(bytes)
}

fn download() -> Result<Vec<u8>, ureq::Error> {
    // Windows brings its own TLS; elsewhere rustls with Mozilla's roots.
    let tls = if cfg!(windows) {
        TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
    } else {
        TlsConfig::builder()
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(tls.build())
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
        .user_agent("kinda-mid")
        .build()
        .into();
    let body = agent.get(URL).call()?.into_body();
    body.into_with_config().limit(MAX_BYTES).read_to_vec()
}

// Whole or not at all: another instance may be reading it.
fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

fn session(bytes: &[u8]) -> Result<Session, String> {
    let environment = ort::init()
        .with_name("kinda-mid")
        .build()
        .map_err(|error| format!("ONNX Runtime: {error}"))?;
    Session::builder(&environment)
        .and_then(|builder| builder.with_inter_threads(1).map_err(Into::into))
        .and_then(|builder| builder.with_intra_threads(1).map_err(Into::into))
        .and_then(|builder| {
            // Without it the session would quietly fall back to the CPU, at two cores.
            builder
                .with_execution_providers([ort::ep::WebGPU::default().build().error_on_failure()])
                .map_err(Into::into)
        })
        .and_then(|mut builder| builder.commit_from_memory(bytes))
        .map_err(|error| format!("WebGPU session: {error}"))
}

/// Loads ONNX Runtime and builds an environment; given a model, also opens a session on the
/// WebGPU execution provider, failing rather than falling back to the CPU. Returns what it
/// found, for `kinda-mid --beats-check [MODEL]`.
pub fn check(model: Option<&Path>) -> Result<String, String> {
    let info = ort::info();
    let Some(model) = model else {
        return match ort::init().with_name("kinda-mid").build() {
            Ok(_) => Ok(format!("{info}: environment built (no model given)")),
            Err(error) => Err(format!("{info}: environment: {error}")),
        };
    };
    let bytes = std::fs::read(model).map_err(|error| format!("{}: {error}", model.display()))?;
    let session = session(&bytes).map_err(|error| format!("{info}: {error}"))?;
    Ok(format!(
        "{info}: WebGPU session with {} inputs and {} outputs",
        session.inputs().len(),
        session.outputs().len()
    ))
}

pub(super) struct Model {
    session: Session,
    // `WINDOW` rows of `MELS`, oldest first.
    window: Vec<f32>,
}

impl Model {
    pub(super) fn new(bytes: &[u8]) -> Result<Self, String> {
        let mut model = Self {
            session: session(bytes)?,
            window: vec![0.0; WINDOW * MELS],
        };
        // The first pass compiles the shaders; better now than on the first beat.
        model.run(&[[0.0; MELS]], |_, _| {})?;
        Ok(model)
    }

    /// Slides `frames` (at most `REAL`) into the window without looking.
    pub(super) fn slide(&mut self, frames: &[MelFrame]) {
        let new = frames.len() * MELS;
        let real = REAL * MELS;
        self.window.copy_within(new..real, 0);
        self.window[real - new..real].copy_from_slice(frames.as_flattened());
    }

    /// Slides `frames` in and gives each one's beat and downbeat logits, oldest first.
    pub(super) fn run(
        &mut self,
        frames: &[MelFrame],
        mut logits: impl FnMut(f32, f32),
    ) -> Result<(), String> {
        self.slide(frames);
        let failed = |error: ort::Error| format!("a pass of the model: {error}");
        let input = TensorRef::from_array_view(([1, WINDOW, MELS], &self.window[..]));
        let outputs = self
            .session
            .run(ort::inputs!["logmel" => input.map_err(failed)?])
            .map_err(failed)?;
        let read = |name: &str| {
            let (_, values) = outputs[name].try_extract_tensor::<f32>().map_err(failed)?;
            values
                .get(REAL - frames.len()..REAL)
                .ok_or_else(|| format!("{name} has {} values", values.len()))
        };
        for (&beat, &downbeat) in read("beat")?.iter().zip(read("downbeat")?) {
            logits(beat, downbeat);
        }
        Ok(())
    }
}
