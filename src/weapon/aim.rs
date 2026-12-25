/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Bringing a weapon to the eye (handoff W3): how far it has come
//! ([`AimBlend`]) and which holds of the rifle takes that makes
//! ([`holds`]). Whoever owns a character moves the blend on and writes
//! the holds to its rifle layer; the player does in `player::weapon`.
//!
//! | Situation | Hold |
//! |---|---|
//! | Weapon up, not aiming | `Ready`, at every height on the feet |
//! | Aiming, standing | `Sight` |
//! | Aiming, crouched | `CrouchSight`, by the crouch height |
//! | Prone | `ProneSight`, the whole body, aiming or not |
//!
//! The times are data (`assets/data/weapon_aim.ron`, and the weapon's
//! own `aim_seconds`).

use bevy::prelude::*;
use serde::Deserialize;

use super::carry::ease;
use crate::core::tiered_textures::on_disk;

const AIM_FILE: &str = "data/weapon_aim.ron";

/// The holds of the rifle takes, by name.
pub const READY: &str = "Ready";
pub const SIGHT: &str = "Sight";
pub const CROUCH_SIGHT: &str = "CrouchSight";
pub const PRONE_SIGHT: &str = "ProneSight";

#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AimTuning {
    /// Seconds from the eye back to the ready.
    pub back_s: f32,
}

impl AimTuning {
    pub fn load() -> Self {
        let path = on_disk(AIM_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        assert!(
            tuning.back_s > 0.0,
            "{AIM_FILE}: lowering a weapon takes time"
        );
        tuning
    }
}

#[cfg(test)]
impl AimTuning {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(include_str!("../../assets/data/weapon_aim.ron"), AIM_FILE)
    }
}

/// How far a weapon is on its way to the eye.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct AimBlend {
    /// The aim is on: asked for, and nothing stops it.
    pub on: bool,
    /// The share of the time to the eye that has passed, 0 to 1.
    pub progress: f32,
}

impl AimBlend {
    /// Moves it on by `dt` seconds toward the eye or back: `to_eye_s`
    /// seconds all the way up, `back_s` all the way down.
    pub fn step(&mut self, on: bool, to_eye_s: f32, back_s: f32, dt: f32) {
        self.on = on;
        let rate = if on {
            1.0 / to_eye_s.max(1e-3)
        } else {
            -1.0 / back_s.max(1e-3)
        };
        self.progress = (self.progress + rate * dt).clamp(0.0, 1.0);
    }

    /// The share of the pose and of the view that is down the sights,
    /// eased at both ends.
    pub fn blend(&self) -> f32 {
        ease(self.progress)
    }
}

/// The share of the rifle layer each hold has: `aim` the aim blend,
/// `crouch` the stance (0 standing, 1 the lowest crouch), `prone` how
/// far down the body is lying (1 prone). They add up to one.
pub fn holds(aim: f32, crouch: f32, prone: f32) -> [(&'static str, f32); 4] {
    let (aim, crouch, prone) = (
        aim.clamp(0.0, 1.0),
        crouch.clamp(0.0, 1.0),
        prone.clamp(0.0, 1.0),
    );
    let up = 1.0 - prone;
    [
        (READY, up * (1.0 - aim)),
        (SIGHT, up * aim * (1.0 - crouch)),
        (CROUCH_SIGHT, up * aim * crouch),
        (PRONE_SIGHT, prone),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The holds table of the handoff, and all of the layer between
    /// them whatever the blend.
    #[test]
    fn the_holds_are_the_table() {
        let of = |aim, crouch, prone| holds(aim, crouch, prone).map(|(_, share)| share);
        assert_eq!(of(0.0, 0.0, 0.0), [1.0, 0.0, 0.0, 0.0]);
        // Not aiming it is the ready at every crouch height.
        assert_eq!(of(0.0, 0.7, 0.0), [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(of(1.0, 0.0, 0.0), [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(of(1.0, 1.0, 0.0), [0.0, 0.0, 1.0, 0.0]);
        // Half way down the two sighted holds share it.
        assert_eq!(of(1.0, 0.5, 0.0), [0.0, 0.5, 0.5, 0.0]);
        // Prone is the whole body's take, aiming or not.
        assert_eq!(of(0.0, 0.0, 1.0), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(of(1.0, 0.3, 1.0), [0.0, 0.0, 0.0, 1.0]);
        for step in 0..=1000 {
            let t = step as f32 / 1000.0;
            let total: f32 = of(t, (t * 7.0).fract(), (t * 3.0).fract()).iter().sum();
            assert!((total - 1.0).abs() < 1e-5);
        }
    }

    /// To the eye in the weapon's time and back in the file's, eased,
    /// with no jump on the way and none when it turns round.
    #[test]
    fn the_blend_takes_its_time() {
        let tuning = AimTuning::from_repository();
        assert_eq!(tuning.back_s, 0.2);
        let mut aim = AimBlend::default();
        let dt = 1.0 / 240.0;
        let mut last = 0.0;
        let mut took = 0.0;
        while aim.progress < 1.0 {
            aim.step(true, 0.25, tuning.back_s, dt);
            took += dt;
            assert!(aim.blend() >= last && aim.blend() - last < 0.04);
            last = aim.blend();
        }
        assert!((took - 0.25).abs() < 0.01, "{took}");
        assert_eq!(aim.blend(), 1.0);
        took = 0.0;
        while aim.progress > 0.0 {
            aim.step(false, 0.25, tuning.back_s, dt);
            took += dt;
            assert!(aim.blend() <= last && last - aim.blend() < 0.04);
            last = aim.blend();
        }
        assert!((took - 0.2).abs() < 0.01, "{took}");
        // Turned round half way, it goes on from where it is.
        aim.step(true, 0.25, tuning.back_s, 0.125);
        let half = aim.blend();
        aim.step(false, 0.25, tuning.back_s, dt);
        assert!(half - aim.blend() < 0.04 && aim.blend() < half);
    }
}
