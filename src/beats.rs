// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler

//! Beat tracking (Cargo feature `beats`): Live Zero (Beat This!'s online model) on ONNX Runtime's
//! WebGPU execution provider, from pyke's prebuilt 1.31 build. What it was measured on and why it
//! runs this way is in tools/beat-export/README.md.
//!
//! Captured audio goes to a thread of its own (`live`) as it arrives, stamped with when it was
//! captured. There it becomes log-mel frames (`mel`), every eight of them one pass of the model
//! over the last five seconds (`model`), and its logits beats (`pick`). The interface feeds those
//! to a clock (`clock`) that predicts the beats to come, so what is drawn lands on them however
//! late the model reports.
//!
//! Without the feature `Beats` is a stand-in that does nothing (`off`).

use crate::visuals::envelopes::{ATTACK_S, RELEASE_S};
use std::cell::RefCell;
use std::rc::Rc;

#[cfg(feature = "beats")]
mod clock;
#[cfg(all(test, feature = "beats"))]
mod fixture;
#[cfg(feature = "beats")]
mod live;
#[cfg(feature = "beats")]
mod mel;
#[cfg(feature = "beats")]
mod model;
#[cfg(not(feature = "beats"))]
mod off;
#[cfg(feature = "beats")]
mod pick;

#[cfg(feature = "beats")]
pub(crate) use live::Beats;
#[cfg(feature = "beats")]
pub use model::check;
#[cfg(not(feature = "beats"))]
pub(crate) use off::Beats;

/// The audio side feeds it and the backdrop asks it, both on the interface's thread.
pub(crate) type BeatsHandle = Rc<RefCell<Beats>>;

/// How big a beat inside a bar swells, against 1 for the one that starts it.
const BEAT_SWELL: f32 = 0.65;

/// The predicted beats around a moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Position {
    /// Seconds since the last beat, and whether it started a bar.
    pub since: f64,
    pub last_starts_bar: bool,
    /// Seconds until the next one, and whether it will.
    pub until: f64,
    pub next_starts_bar: bool,
}

impl Position {
    /// The envelope of beats here, 0..=1: it rises into each beat, peaks on it, and falls away,
    /// at the pace of everything else that moves with the music.
    pub(crate) fn swell(&self) -> f32 {
        let size = |starts_bar| if starts_bar { 1.0 } else { BEAT_SWELL };
        let fall = size(self.last_starts_bar) * (-self.since as f32 / RELEASE_S[0]).exp();
        let rise = size(self.next_starts_bar) * (-self.until as f32 / ATTACK_S).exp();
        fall.max(rise)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swell_peaks_on_the_beat_and_is_bigger_on_the_bar() {
        let at = |since: f64, last_starts_bar, next_starts_bar| Position {
            since,
            last_starts_bar,
            until: 0.5 - since,
            next_starts_bar,
        };
        assert_eq!(at(0.0, true, false).swell(), 1.0);
        assert_eq!(at(0.0, false, false).swell(), BEAT_SWELL);
        // It meets itself across a beat, and is well down between two.
        let into = at(0.4999, false, true).swell();
        assert!((into - 1.0).abs() < 0.01, "{into}");
        assert!(at(0.35, true, true).swell() < 0.35);
    }
}
