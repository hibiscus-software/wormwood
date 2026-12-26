/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Whether the listener stands under cover.
//!
//! Rays go up from the listener, one straight and eight leaning, and the
//! share of them that something solid stops is the [`Shelter`]'s cover.
//! Anything static with a collider counts, so a roof needs nothing more
//! than that to sound like one (there are none yet but the test shelter,
//! `debug::shelter`; buildings come in a later stage).

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{physics::GameLayer, render::MainCamera};

/// How far up a roof still shelters, metres.
const REACH: f32 = 40.0;
/// Seconds the cover takes to follow the listener under a roof and out.
const SMOOTHING: f32 = 0.35;
/// The rays: how far each ring leans from straight up (radians), how many
/// rays it has and what each of them counts for.
const RINGS: [(f32, usize, f32); 3] = [(0.0, 1, 2.0), (0.6, 4, 1.0), (1.05, 4, 0.5)];

/// The cover over the listener's head.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Shelter {
    /// 0 under the open sky to 1 well under a roof.
    pub cover: f32,
}

/// The cover a vehicle's cab gives the listener sitting in it, 0 to 1
/// (written by `audio::vehicle`). The rays above are cast against the
/// ground and what stands on it, which a vehicle is not part of, so the
/// cab says so itself.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct CabCover(pub f32);

pub(super) fn probe(
    time: Res<Time>,
    cab: Res<CabCover>,
    spatial: SpatialQuery,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut shelter: ResMut<Shelter>,
) {
    let Ok(camera) = camera.single() else {
        return;
    };
    let eye = camera.translation();
    let filter = SpatialQueryFilter::from_mask(GameLayer::Terrain);
    let (mut stopped, mut total) = (0.0, 0.0);
    for (ring, (lean, rays, weight)) in RINGS.into_iter().enumerate() {
        for ray in 0..rays {
            // Alternate rings are turned so their rays fall between.
            let turn = (ray as f32 + 0.5 * ring as f32) / rays as f32 * std::f32::consts::TAU;
            let direction = Vec3::new(lean.sin() * turn.cos(), lean.cos(), lean.sin() * turn.sin());
            let Ok(direction) = Dir3::new(direction) else {
                continue;
            };
            total += weight;
            if spatial
                .cast_ray(eye, direction, REACH, true, &filter)
                .is_some()
            {
                stopped += weight;
            }
        }
    }
    let open_sky = if total > 0.0 { stopped / total } else { 0.0 };
    let target = open_sky.max(cab.0.clamp(0.0, 1.0));
    let cover =
        shelter.cover + (target - shelter.cover) * (1.0 - (-time.delta_secs() / SMOOTHING).exp());
    // Settle, so the resource is not marked changed for ever.
    let cover = if (cover - target).abs() < 1e-3 {
        target
    } else {
        cover
    };
    shelter.set_if_neq(Shelter { cover });
}
