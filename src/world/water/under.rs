/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Under the surface, and what the water sounds like from where one is.
//!
//! [`Submerged`] says whether the main camera is under water. This module
//! thickens the camera's fog to the water's own murk while it is; the rain
//! and the sound read the same answer and leave (`weather::precipitation`,
//! `audio::engine`).
//!
//! [`WaterSound`] is the hook for the water's sound (handoff M3): where
//! the nearest bank of the river and of the brook is from the listener,
//! and how fast the water runs there. Nothing here plays anything. The
//! player's own wading is in `player::LocomotionState`.

use bevy::{pbr::DistanceFog, prelude::*};

use super::{
    data::{Line, Water},
    mesh,
    surface::WaterLook,
};
use crate::{render::MainCamera, sky::metered_illuminance};

/// Whether the main camera is under water.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Submerged {
    /// Metres of water over the camera; zero out of it.
    pub depth: f32,
}

impl Submerged {
    pub fn under(&self) -> bool {
        self.depth > 0.0
    }
}

/// The nearest water of one kind to the listener.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bank {
    /// The nearest point of the water's edge, on its surface.
    pub at: Vec3,
    /// How far that is from the listener over the ground, metres.
    pub distance: f32,
    /// The listener is over the water, between its banks.
    pub inside: bool,
    /// How fast the water runs past that point, m/s, and how broken it
    /// is there, 0 (smooth) to 1 (a riffle).
    pub flow: f32,
    pub riffle: f32,
}

/// What the water's sound needs to know, every frame.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WaterSound {
    pub river: Option<Bank>,
    pub brook: Option<Bank>,
    /// The water under the listener, metres deep; zero on land.
    pub depth: f32,
    /// The listener's ears are under water.
    pub submerged: bool,
}

/// The nearest point of a line's bank to `p`: the line set off by its
/// half width towards `p`.
fn bank_of(line: &Line, half: &[f32], p: Vec2) -> Option<(Vec2, f32, bool, usize)> {
    let near = line.nearest_anywhere(p)?;
    let (a, b) = (line.points()[near.segment], line.points()[near.segment + 1]);
    let on_line = a.lerp(b, near.t);
    let half = half[near.segment] + (half[near.segment + 1] - half[near.segment]) * near.t;
    let out = (p - on_line)
        .try_normalize()
        .unwrap_or_else(|| (b - a).perp().normalize_or_zero());
    Some((
        on_line + out * half,
        (near.distance - half).abs(),
        near.distance < half,
        near.segment,
    ))
}

impl WaterSound {
    /// What a listener at `ear` hears of the water.
    pub fn at(water: &Water, ear: Vec3) -> Self {
        let p = ear.xz();
        let river = water.river().and_then(|river| {
            let (at, distance, inside, _) = bank_of(&river.line, &river.half, p)?;
            // The water a little in from the bank, where it runs.
            let centre = river.line.nearest_anywhere(at)?;
            let (a, b) = (
                river.line.points()[centre.segment],
                river.line.points()[centre.segment + 1],
            );
            let running = at.lerp(a.lerp(b, centre.t), 0.3);
            let flow = river.flow_at(running).length();
            let depth = water.depth_at(running);
            Some(Bank {
                at: Vec3::new(at.x, river.level, at.y),
                distance,
                inside,
                flow,
                riffle: mesh::riffle(flow, depth),
            })
        });
        let brook = water.brook().and_then(|brook| {
            let (at, distance, inside, segment) = bank_of(&brook.line, &brook.half, p)?;
            let flow = brook.speed[segment];
            Some(Bank {
                at: Vec3::new(at.x, brook.surface[segment], at.y),
                distance,
                inside,
                flow,
                // A brook this small is broken water wherever it runs fast.
                riffle: mesh::riffle(flow, 0.12),
            })
        });
        let over = water.at(p);
        Self {
            river,
            brook,
            depth: over.map_or(0.0, |over| over.depth),
            submerged: over.is_some_and(|over| over.surface > ear.y),
        }
    }
}

/// The murk a camera under water looks into, as the screen shows it
/// (after exposure): the water's own colour under the light the exposure
/// is set for.
pub fn murk(look: &WaterLook) -> Vec3 {
    // The same at any exposure: the metered light times the exposure.
    let shown = metered_illuminance(0.0) / 1.2 / std::f32::consts::PI;
    Vec3::from(look.scatter) * shown
}

/// The camera's fog over a distance `visibility`, metres: what is that far
/// off has all but gone (2% of it is left).
pub(super) fn density(visibility: f32) -> f32 {
    50.0f32.ln() / visibility.max(0.05)
}

/// How much of the murk's light is left `depth` metres down: all of it
/// at the surface, a third on the bed of the deepest pool.
fn dimmed(depth: f32) -> f32 {
    0.25 + 0.75 * (-0.3 * depth.max(0.0)).exp()
}

fn update(
    water: Res<Water>,
    look: Res<WaterLook>,
    mut submerged: ResMut<Submerged>,
    mut sound: ResMut<WaterSound>,
    mut camera: Single<(&GlobalTransform, &mut DistanceFog), With<MainCamera>>,
) {
    let (transform, fog) = &mut *camera;
    let eye = transform.translation();
    let heard = WaterSound::at(&water, eye);
    let depth = water
        .at(eye.xz())
        .map_or(0.0, |over| (over.surface - eye.y).max(0.0));
    sound.set_if_neq(heard);
    submerged.set_if_neq(Submerged { depth });

    // Clear air above the water; under it, the water's murk.
    let wanted = if depth > 0.0 {
        density(look.visibility)
    } else {
        0.0
    };
    let FogFalloff::Exponential { density: now } = fog.falloff else {
        return;
    };
    // Less light reaches deeper water: the murk darkens on the way down.
    let murk = murk(&look) * dimmed(depth);
    let colour = Color::linear_rgb(murk.x, murk.y, murk.z);
    if now != wanted || (depth > 0.0 && fog.color != colour) {
        fog.falloff = FogFalloff::Exponential { density: wanted };
        fog.color = colour;
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Submerged>()
        .init_resource::<WaterSound>()
        .add_systems(PostUpdate, update.after(TransformSystems::Propagate));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::water::data::tests::slice01_water;

    /// From the meadow the river is heard where its bank is; in it, one
    /// is between the banks; and the brook is another water.
    #[test]
    fn the_banks_are_where_the_water_ends() {
        let water = slice01_water();
        let river = water.river().unwrap();
        let i = river.line.points().len() / 2;
        let centre = river.line.points()[i];
        let across = (river.line.points()[i + 1] - river.line.points()[i - 1])
            .normalize()
            .perp();
        // 60 m back from the middle of the river, ears 1.7 m up.
        let back = centre + across * 60.0;
        let heard = WaterSound::at(water, Vec3::new(back.x, 3.0, back.y));
        let bank = heard.river.unwrap();
        assert!(!bank.inside && !heard.submerged);
        assert!(
            (bank.distance - (60.0 - river.half[i])).abs() < 1.5,
            "the bank is {} m off, the river {} m wide",
            bank.distance,
            2.0 * river.half[i]
        );
        assert!((bank.at.xz().distance(centre) - river.half[i]).abs() < 1.5);
        assert_eq!(bank.at.y, river.level);
        assert!(bank.flow > 0.02 && bank.flow < 1.5, "{}", bank.flow);
        assert_eq!(heard.depth, 0.0);
        // In the middle of the river, ears under.
        let heard = WaterSound::at(water, Vec3::new(centre.x, river.level - 0.3, centre.y));
        assert!(heard.river.unwrap().inside && heard.submerged);
        assert!(heard.depth > 0.5);
        assert!((heard.river.unwrap().distance - river.half[i]).abs() < 1.0);
        // The brook is heard too, further off or nearer, and runs faster
        // than the river's pools.
        let brook = heard.brook.unwrap();
        assert!((0.4..=0.8).contains(&brook.flow));
    }

    /// 3 m of visibility, in the water's colour, darker deeper down.
    #[test]
    fn the_murk_is_the_waters_colour() {
        let look = WaterLook::default();
        assert_eq!(look.visibility, 3.0);
        assert_eq!(dimmed(0.0), 1.0);
        assert!((0.3..0.4).contains(&dimmed(6.5)), "{}", dimmed(6.5));
        let through = (-density(look.visibility) * look.visibility).exp();
        assert!((through - 0.02).abs() < 1e-4);
        let murk = murk(&look);
        // Dark, and brown: red over green over blue.
        assert!(murk.x > murk.y && murk.y > murk.z);
        assert!(murk.max_element() < 0.05, "{murk}");
    }
}
