// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler
//! The one family of envelopes that everything moving with the music shares: the backdrop's
//! bands now, and anything that pulses or breathes with them later. Each envelope rises toward a
//! louder level with `ATTACK_S` and falls toward a quieter one with its own release, both as
//! one-pole time constants on an exact exponential, so they behave the same at any frame rate.

/// The time constant (s) every envelope rises with.
pub(crate) const ATTACK_S: f32 = 0.04;
/// The bass, mid and treble releases (s): the room breathes with the music.
pub(crate) const RELEASE_S: [f32; 3] = [0.3, 0.3, 0.4];

/// The onset envelope's release (s): the shortest of the band releases, so successive hits
/// stay apart.
pub(crate) const ONSET_RELEASE_S: f32 = RELEASE_S[0];

/// One step of an envelope from `current` toward `target`, `dt` seconds later, rising with
/// `ATTACK_S` and falling with `release`.
pub(crate) fn follow(current: f32, target: f32, dt: f32, release: f32) -> f32 {
    let tau = if target > current { ATTACK_S } else { release };
    current + (target - current) * (1.0 - (-dt / tau).exp())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_envelope_rises_in_one_attack_and_falls_in_one_release_time_constant() {
        let e = (-1.0f32).exp();
        let up = follow(0.0, 1.0, ATTACK_S, RELEASE_S[0]);
        assert!((up - (1.0 - e)).abs() < 1e-6, "{up}");
        let down = follow(1.0, 0.0, RELEASE_S[2], RELEASE_S[2]);
        assert!((down - e).abs() < 1e-6, "{down}");
        // Frame-rate independent: two half steps land where one whole step does.
        let half = follow(follow(0.0, 1.0, 0.01, 0.3), 1.0, 0.01, 0.3);
        assert!((half - follow(0.0, 1.0, 0.02, 0.3)).abs() < 1e-6);
    }
}
