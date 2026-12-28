// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler

//! Beat tracking (Cargo feature `beats`): Live Zero on ONNX Runtime's WebGPU execution provider,
//! from pyke's prebuilt 1.31 build (tools/beat-export/README.md, Stages A and B). So far only the
//! check that a built or packaged binary finds ONNX Runtime and Dawn; the beat clock is Stage B
//! step 2.

use std::path::Path;

/// Loads ONNX Runtime and builds an environment; given a model, also opens a session on the
/// WebGPU execution provider, failing rather than falling back to the CPU. Returns what it
/// found, for `kinda-mid --beats-check [MODEL]`.
pub fn check(model: Option<&Path>) -> Result<String, String> {
    let info = ort::info();
    let environment = ort::init()
        .with_name("kinda-mid")
        .build()
        .map_err(|error| format!("{info}: environment: {error}"))?;
    let Some(model) = model else {
        return Ok(format!("{info}: environment built (no model given)"));
    };
    let bytes = std::fs::read(model).map_err(|error| format!("{}: {error}", model.display()))?;
    let session = ort::session::Session::builder(&environment)
        .and_then(|builder| {
            builder
                .with_execution_providers([ort::ep::WebGPU::default().build().error_on_failure()])
                .map_err(Into::into)
        })
        .and_then(|mut builder| builder.commit_from_memory(&bytes))
        .map_err(|error| format!("{info}: WebGPU session: {error}"))?;
    Ok(format!(
        "{info}: WebGPU session with {} inputs and {} outputs",
        session.inputs().len(),
        session.outputs().len()
    ))
}
