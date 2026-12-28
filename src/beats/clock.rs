// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler

//! The beat clock. The model reports a beat up to a couple of hundred milliseconds after it was
//! played, so nothing drawn can wait for it. The clock fits a steady grid through the last beats
//! and answers, for any moment, how far away the beats around it are: pulses are drawn from that
//! prediction. It also votes on which beat starts the bar, since the model's own downbeats
//! wander (tools/beat-export/README.md).
//!
//! Times are seconds on one monotonic clock, the one the audio was stamped with.

use super::Position;
use std::collections::VecDeque;

/// Beats the grid is fitted through.
const FIT_BEATS: usize = 8;
/// Beats at a steady interval needed before the clock starts.
const LOCK_BEATS: usize = 4;
/// How much intervals may differ from their median to count as steady.
const STEADY: f64 = 0.15;
/// The tempos it follows: seconds a beat (240 to 40 BPM).
const PERIOD_S: (f64, f64) = (0.25, 1.5);
/// A beat this far off the grid (share of a beat) is not on it.
const OFF_GRID: f64 = 0.18;
/// Off-grid beats in a row after which the grid is wrong.
const MAX_STRAYS: usize = 3;
/// How long the clock runs on without a beat: this many beats, and at least this long (s).
const COAST_BEATS: f64 = 4.0;
const COAST_S: f64 = 2.5;
/// Bars of three and four beats are told apart by votes that halve every this many beats.
const METERS: [i64; 2] = [3, 4];
const VOTE_HALF_LIFE: f32 = 16.0;
/// A new bar takes over only with this many times the old one's votes.
const BAR_MARGIN: f32 = 1.25;
/// The least votes, and the least share of all votes, for a bar to be believed. Two beats of a
/// bar sharing the votes evenly (a two-beat pattern) still make one; three do not.
const BAR_VOTES: f32 = 1.5;
const BAR_SHARE: f32 = 0.4;

/// A beat the model found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Beat {
    pub time: f64,
    pub confidence: f32,
    pub downbeat: Option<f32>,
}

#[derive(Debug, Clone, Copy)]
struct Grid {
    // The beat numbered `index` falls at `time`.
    index: i64,
    time: f64,
    period: f64,
}

#[derive(Debug, Default)]
pub(super) struct BeatClock {
    grid: Option<Grid>,
    // The beats the grid is fitted through, by number.
    fitted: VecDeque<(i64, Beat)>,
    // The last beats heard, on the grid or not, to start (again) from.
    heard: VecDeque<Beat>,
    strays: usize,
    votes: [[f32; 4]; 2],
    // The bar in use: which of `METERS`, and which beat of it comes first.
    bar: Option<(usize, i64)>,
}

impl BeatClock {
    pub(super) fn observe(&mut self, beat: Beat) {
        self.heard.push_back(beat);
        if self.heard.len() > LOCK_BEATS {
            self.heard.pop_front();
        }
        let Some(grid) = self.grid.filter(|grid| !grid.expired(beat.time)) else {
            self.start();
            return;
        };
        let steps = (beat.time - grid.time) / grid.period;
        let index = grid.index + steps.round() as i64;
        let repeated = self.fitted.back().is_some_and(|&(last, _)| index <= last);
        if (steps - steps.round()).abs() > OFF_GRID || repeated {
            self.strays += 1;
            if self.strays >= MAX_STRAYS {
                self.start();
            }
            return;
        }
        self.strays = 0;
        self.place(index, beat);
        self.fit();
    }

    /// The predicted beats around `time`, while the clock is running.
    pub(super) fn at(&self, time: f64) -> Option<Position> {
        let grid = self.grid.filter(|grid| !grid.expired(time))?;
        let steps = (time - grid.time) / grid.period;
        let last = steps.floor();
        let index = grid.index + last as i64;
        Some(Position {
            since: (steps - last) * grid.period,
            last_starts_bar: self.starts_bar(index),
            until: (last + 1.0 - steps) * grid.period,
            next_starts_bar: self.starts_bar(index + 1),
        })
    }

    pub(super) fn bpm(&self) -> Option<f64> {
        self.grid.map(|grid| 60.0 / grid.period)
    }

    // Starts the grid over from the last beats heard, if they are steady.
    fn start(&mut self) {
        let heard = std::mem::take(&mut self.heard);
        *self = Self::default();
        self.heard = heard;
        if self.heard.len() < LOCK_BEATS {
            return;
        }
        let gaps: Vec<f64> = self
            .heard
            .iter()
            .zip(self.heard.iter().skip(1))
            .map(|(a, b)| b.time - a.time)
            .collect();
        let mut sorted = gaps.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let steady = gaps
            .iter()
            .all(|gap| (gap - median).abs() <= STEADY * median);
        if !steady || !(PERIOD_S.0..=PERIOD_S.1).contains(&median) {
            return;
        }
        for (index, beat) in self.heard.clone().into_iter().enumerate() {
            self.place(index as i64, beat);
        }
        self.fit();
    }

    fn place(&mut self, index: i64, beat: Beat) {
        self.vote(index, beat.downbeat);
        self.fitted.push_back((index, beat));
        if self.fitted.len() > FIT_BEATS {
            self.fitted.pop_front();
        }
    }

    // The line through the fitted beats' times, least squares weighted by confidence. The model
    // times beats to 20 ms frames; the fit evens that out.
    fn fit(&mut self) {
        let Some(&(newest, Beat { time: base, .. })) = self.fitted.back() else {
            return;
        };
        let points = || {
            self.fitted.iter().map(|&(index, beat)| {
                (
                    (index - newest) as f64,
                    beat.time - base,
                    f64::from(beat.confidence),
                )
            })
        };
        let total: f64 = points().map(|(_, _, w)| w).sum();
        let mean_x = points().map(|(x, _, w)| x * w).sum::<f64>() / total;
        let mean_y = points().map(|(_, y, w)| y * w).sum::<f64>() / total;
        let spread: f64 = points().map(|(x, _, w)| w * (x - mean_x).powi(2)).sum();
        let slope: f64 = points()
            .map(|(x, y, w)| w * (x - mean_x) * (y - mean_y))
            .sum::<f64>()
            / spread;
        if slope.is_finite() && (PERIOD_S.0..=PERIOD_S.1).contains(&slope) {
            self.grid = Some(Grid {
                index: newest,
                time: base + mean_y - slope * mean_x,
                period: slope,
            });
        }
    }

    fn vote(&mut self, index: i64, downbeat: Option<f32>) {
        let keep = 0.5f32.powf(1.0 / VOTE_HALF_LIFE);
        for (meter, votes) in METERS.iter().zip(&mut self.votes) {
            votes.iter_mut().for_each(|vote| *vote *= keep);
            votes[index.rem_euclid(*meter) as usize] += downbeat.unwrap_or(0.0);
        }
        let score = |(meter, first): (usize, i64)| self.votes[meter][first as usize];
        let best = (0..METERS.len())
            .flat_map(|meter| (0..METERS[meter]).map(move |first| (meter, first)))
            // Ties go to four beats a bar, by far the commoner.
            .max_by(|a, b| score(*a).total_cmp(&score(*b)).then(a.0.cmp(&b.0)));
        let Some(best) = best else { return };
        let believed = |bar| {
            let total: f32 = self.votes[0].iter().sum();
            score(bar) >= BAR_VOTES && score(bar) >= BAR_SHARE * total
        };
        self.bar = match self.bar {
            Some(bar) if believed(bar) && score(best) <= BAR_MARGIN * score(bar) => Some(bar),
            _ => Some(best).filter(|&best| believed(best)),
        };
    }

    fn starts_bar(&self, index: i64) -> bool {
        self.bar
            .is_some_and(|(meter, first)| index.rem_euclid(METERS[meter]) == first)
    }
}

impl Grid {
    fn expired(&self, time: f64) -> bool {
        time - self.time > (COAST_BEATS * self.period).max(COAST_S)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beat(time: f64) -> Beat {
        // To the model's 20 ms frames.
        Beat {
            time: (time * 50.0).round() / 50.0,
            confidence: 0.9,
            downbeat: None,
        }
    }

    fn running(period: f64, beats: usize) -> BeatClock {
        let mut clock = BeatClock::default();
        for i in 0..beats {
            clock.observe(beat(i as f64 * period));
        }
        clock
    }

    // How far (s) the clock's nearest beat is from `time`.
    fn miss(clock: &BeatClock, time: f64) -> f64 {
        let position = clock.at(time).expect("running");
        position.since.min(position.until)
    }

    #[test]
    fn it_predicts_the_next_beats_to_within_a_few_milliseconds() {
        for bpm in [64.0, 87.0, 120.0, 143.0, 174.0] {
            let period = 60.0 / bpm;
            assert!(running(period, 3).at(3.0 * period).is_none(), "{bpm}");
            let clock = running(period, 12);
            assert!((clock.bpm().unwrap() - bpm).abs() < 0.8, "{bpm}");
            for ahead in 12..15 {
                let miss = miss(&clock, f64::from(ahead) * period);
                assert!(miss < 0.015, "{bpm} BPM, beat {ahead}: {miss} s");
            }
        }
    }

    #[test]
    fn extra_and_missing_beats_do_not_move_it() {
        let period = 0.69;
        let mut clock = running(period, 8);
        for i in 8..24 {
            if i % 5 != 0 {
                clock.observe(beat(f64::from(i) * period));
            }
            if i % 3 == 0 {
                clock.observe(beat((f64::from(i) + 0.5) * period));
            }
            assert!(miss(&clock, (f64::from(i) + 1.0) * period) < 0.02, "{i}");
        }
    }

    #[test]
    fn it_follows_a_new_song_within_a_few_beats() {
        let mut clock = running(60.0 / 87.0, 20);
        let start = 20.0 * 60.0 / 87.0 + 0.23;
        for i in 0..7 {
            clock.observe(beat(start + f64::from(i) * 0.5));
        }
        assert!((clock.bpm().unwrap() - 120.0).abs() < 2.0);
        assert!(miss(&clock, start + 7.0 * 0.5) < 0.02);
    }

    #[test]
    fn it_coasts_through_a_break_then_stops() {
        let clock = running(0.5, 12);
        let last = 11.0 * 0.5;
        assert!(clock.at(last + 2.4).is_some());
        assert!(clock.at(last + 2.7).is_none());
    }

    #[test]
    fn irregular_beats_never_start_it() {
        let mut clock = BeatClock::default();
        for time in [0.0, 0.4, 1.1, 1.4, 2.3, 2.6, 3.6, 3.9] {
            clock.observe(beat(time));
            assert!(clock.at(time).is_none(), "{time}");
        }
    }

    // Which of `beats` beats at 0.5 s the clock says start a bar, given the model's downbeats.
    fn bars(beats: i32, model: impl Fn(i32) -> bool) -> Vec<i32> {
        let mut clock = BeatClock::default();
        let mut found = Vec::new();
        for i in 0..beats {
            let time = f64::from(i) * 0.5;
            if clock.at(time - 0.05).is_some_and(|p| p.next_starts_bar) {
                found.push(i);
            }
            clock.observe(Beat {
                downbeat: model(i).then_some(0.9),
                ..beat(time)
            });
        }
        found
    }

    #[test]
    fn bars_outvote_stray_downbeats() {
        // The fixture's own downbeats at hop 8: beats 3, 7, 11 are right; 9 and 10 are not.
        let strays = |i| [3, 7, 9, 10, 11].contains(&(i % 16)) || i % 16 == 15;
        let found = bars(48, strays);
        assert!(found.len() >= 9, "{found:?}");
        assert!(found.iter().all(|i| i % 4 == 3), "{found:?}");
        let waltz = bars(30, |i| i % 3 == 1);
        assert!(waltz.len() >= 7 && waltz.iter().all(|i| i % 3 == 1));
        // Every second beat marked: one of them is kept, without wavering.
        let two = bars(60, |i| i % 2 == 0);
        assert!(two.len() >= 12, "{two:?}");
        assert!(two.windows(2).all(|pair| pair[1] - pair[0] == 4), "{two:?}");
        assert!(bars(30, |_| false).is_empty());
        assert!(bars(30, |_| true).is_empty(), "no beat stands out");
    }
}
