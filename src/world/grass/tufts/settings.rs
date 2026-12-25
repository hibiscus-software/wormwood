/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The tufts' budget for each quality tier: how thick each class stands
//! at its densest, how far it is drawn and how far it casts shadows.

use bevy::prelude::*;

use super::recipe::{Class, TUFT_PATCH};
use crate::core::{GraphicsQuality, GrassQuality};

/// Steps a patch's slot count comes in: eighths of the class's full count.
pub const SLOT_STEPS: u32 = 8;
/// The share of a class's range past which its tufts show one card of
/// their two (and the whole reed one of its halves): tall, flowers, leafy.
pub const ONE_CARD_FROM: [f32; 3] = [0.15, 0.3, 0.5];
/// Every class thins with distance: full to this share of its range,
/// then down to `THIN_LEAST` of the stand at the end of it.
pub const THIN_FROM: f32 = 0.2;
pub const THIN_LEAST: [f32; 3] = [0.25, 0.4, 0.6];

/// The active tuft budget.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct TuftSettings {
    /// Tufts to the square metre where a class stands thickest: tall,
    /// flowers (inside a group), leafy.
    pub density: [f32; 3],
    /// How far each class is drawn, metres.
    pub range: [f32; 3],
    /// Tufts nearer than this cast shadows, metres; zero for none.
    pub shadow_distance: f32,
}

impl TuftSettings {
    pub fn for_quality(quality: GraphicsQuality) -> Self {
        match quality {
            GraphicsQuality::Low => Self {
                density: [0.08, 0.15, 0.1],
                range: [90.0, 40.0, 25.0],
                shadow_distance: 0.0,
            },
            GraphicsQuality::Medium => Self {
                density: [0.13, 0.22, 0.15],
                range: [120.0, 55.0, 35.0],
                shadow_distance: 10.0,
            },
            GraphicsQuality::High => Self {
                density: [0.18, 0.3, 0.2],
                range: [160.0, 70.0, 45.0],
                shadow_distance: 16.0,
            },
            GraphicsQuality::Ultra => Self {
                density: [0.26, 0.45, 0.3],
                range: [200.0, 90.0, 60.0],
                shadow_distance: 24.0,
            },
        }
    }

    /// Slots of a class to a patch.
    pub fn slots(&self, class: Class) -> u32 {
        ((self.density[class as usize] * TUFT_PATCH * TUFT_PATCH).round() as u32).max(SLOT_STEPS)
    }

    /// The furthest any class is drawn.
    pub fn furthest(&self) -> f32 {
        self.range.iter().copied().fold(0.0, f32::max)
    }

    /// The share of a class's stand left at `distance`. Same as `thin`
    /// in the shader.
    pub fn thin(&self, class: Class, distance: f32) -> f32 {
        let range = self.range[class as usize];
        let t = ((distance / range - THIN_FROM) / (1.0 - THIN_FROM)).clamp(0.0, 1.0);
        1.0 - (1.0 - THIN_LEAST[class as usize]) * t
    }

    /// The slots a patch needs whose thickest place has `most` of the
    /// class's stand and whose nearest point is `distance` away: every
    /// slot past them has a rank no place in the patch reaches.
    pub fn lod_slots(&self, class: Class, most: f32, distance: f32) -> u32 {
        let full = self.slots(class);
        let needed = (most * self.thin(class, distance)).clamp(0.0, 1.0);
        let steps = (needed * SLOT_STEPS as f32).ceil() as u32;
        (full * steps).div_ceil(SLOT_STEPS)
    }

    /// Whether a patch that far off shows one card to a tuft.
    pub fn one_card(&self, class: Class, distance: f32) -> bool {
        distance > ONE_CARD_FROM[class as usize] * self.range[class as usize]
    }
}

pub(super) fn build(app: &mut App) {
    app.insert_resource(TuftSettings::for_quality(GraphicsQuality::default()))
        .add_systems(
            PreUpdate,
            follow_quality.run_if(resource_exists_and_changed::<GrassQuality>),
        );
}

fn follow_quality(quality: Res<GrassQuality>, mut settings: ResMut<TuftSettings>) {
    settings.set_if_neq(TuftSettings::for_quality(quality.0));
}
