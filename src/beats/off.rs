// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler

//! A build without beat tracking: nothing is fed and no beat is ever found.

use super::Position;
use crate::dsp::AudioFormat;
use std::time::Instant;

#[derive(Default)]
pub(crate) struct Beats;

impl Beats {
    /// Whether this build can track beats at all.
    pub(crate) const AVAILABLE: bool = false;

    pub(crate) fn set(&mut self, _on: bool, _offset_ms: i32) {}

    pub(crate) fn audio(&mut self, _samples: &[f32], _format: AudioFormat) {}

    pub(crate) fn silence(&mut self, _frames: u64, _format: AudioFormat) {}

    pub(crate) fn reset(&mut self) {}

    pub(crate) fn stamp(&mut self, _end: Instant) {}

    pub(crate) fn position(&mut self, _now: Instant) -> Option<Position> {
        None
    }

    pub(crate) fn status(&self) -> Option<String> {
        None
    }
}
