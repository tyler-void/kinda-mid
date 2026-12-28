// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler

//! Beats from Live Zero's logits, one frame at a time: beat_this_live's own causal peak picking
//! (`shifted_causal_local_max`, with a lookahead of one frame), ported as published.
//!
//! The model is trained to predict early, so a beat falls after its peak: by 40 ms, two frames,
//! measured on drum hits at known times (tools/beat-export/alignment.py; the published code's
//! own `shift` of three would put it 20 ms late, and none 40 ms early). A peak is confirmed one
//! frame after it.

use std::collections::VecDeque;

/// How many frames after its peak a beat falls.
const PEAK_TO_BEAT: i64 = 2;
/// The least logit of a beat or a downbeat.
const THRESHOLD: f32 = 1.0;
/// Frames between two beats, and between two downbeats, at the least.
const BEAT_COOLDOWN: i64 = 5;
const DOWNBEAT_COOLDOWN: i64 = 10;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Pick {
    /// The frame the beat falls on, counted from the stream's first.
    pub frame: i64,
    /// The model's probability that this is a beat.
    pub confidence: f32,
    /// The model's probability that it starts a bar, if it says so.
    pub downbeat: Option<f32>,
}

#[derive(Debug, Default)]
pub(super) struct Picker {
    // The last three frames' logits, beat and downbeat.
    recent: VecDeque<(f32, f32)>,
    frame: i64,
    last_beat: Option<i64>,
    last_downbeat: Option<i64>,
}

fn probability(logit: f32) -> f32 {
    1.0 / (1.0 + (-logit).exp())
}

impl Picker {
    pub(super) fn push(&mut self, beat: f32, downbeat: f32) -> Option<Pick> {
        let now = self.frame;
        self.frame += 1;
        self.recent.push_back((beat, downbeat));
        if self.recent.len() > 3 {
            self.recent.pop_front();
        }
        if self.recent.len() < 3 {
            return None;
        }
        let centre = self.recent[1].0;
        let rested =
            |last: Option<i64>, cooldown| last.is_none_or(|last: i64| now - last >= cooldown);
        if centre < THRESHOLD
            || centre < self.recent[0].0
            || centre < self.recent[2].0
            || !rested(self.last_beat, BEAT_COOLDOWN)
        {
            return None;
        }
        self.last_beat = Some(now);
        let bar = self.recent.iter().map(|r| r.1).fold(f32::MIN, f32::max);
        let starts_bar = bar >= THRESHOLD && rested(self.last_downbeat, DOWNBEAT_COOLDOWN);
        if starts_bar {
            self.last_downbeat = Some(now);
        }
        Some(Pick {
            // The peak is the frame before this one.
            frame: now - 1 + PEAK_TO_BEAT,
            confidence: probability(centre),
            downbeat: starts_bar.then(|| probability(bar)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;

    // The peak frames of the beats and of the downbeats among them.
    fn picks(prefix: &str, suffix: &str) -> (Vec<i64>, Vec<i64>) {
        let beat = fixture::floats(&format!("beat_{suffix}.f32"));
        let downbeat = fixture::floats(&format!("{prefix}_{suffix}.f32"));
        let mut picker = Picker::default();
        let picks: Vec<Pick> = beat
            .into_iter()
            .zip(downbeat)
            .filter_map(|(beat, downbeat)| picker.push(beat, downbeat))
            .collect();
        assert!(picks.iter().all(|pick| pick.confidence > 0.73));
        (
            picks.iter().map(|pick| pick.frame - PEAK_TO_BEAT).collect(),
            picks
                .iter()
                .filter(|pick| pick.downbeat.is_some())
                .map(|pick| pick.frame - PEAK_TO_BEAT)
                .collect(),
        )
    }

    #[test]
    fn picks_match_the_published_postprocessor() {
        // Its picks (peak frames) on the fixture's logits, from parity.py's `picked`: one 512-frame
        // pass, and 256-frame windows every 8 frames, as the app runs the model.
        assert_eq!(
            picks("downbeat", "onnx"),
            (
                vec![
                    37, 71, 107, 142, 177, 212, 247, 282, 317, 353, 388, 425, 458, 493
                ],
                vec![71, 142, 282, 425],
            )
        );
        assert_eq!(
            picks("downbeat", "256_hop8"),
            (
                vec![
                    37, 70, 106, 141, 176, 212, 247, 282, 317, 352, 385, 425, 457, 493
                ],
                vec![141, 282, 352, 385, 425],
            )
        );
    }
}
