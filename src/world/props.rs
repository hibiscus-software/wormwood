/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Dynamic props. For now a handful of crates near the spawn point that prove
//! the player and physics interact.
//!
//! Props get wet with everything else: one with [`Wettable`] has its
//! material darkened and glossed by the water on the surfaces
//! (`SurfaceWater`, from `weather::wetness`), as the ground and the grass
//! are in their shaders.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    map::SpawnPoint,
    terrain::{Heightmap, ground::SurfaceWater},
};
use crate::{app::AppState, physics::GameLayer, weather::precipitation::occlusion::RainCover};

/// Density of the crates, kg/m³ (light timber).
const CRATE_DENSITY: f32 = 200.0;

/// Crates as (x, z, edge length), placed in front of the spawn point (-Z).
const CRATES: [(f32, f32, f32); 8] = [
    (-2.0, -6.0, 1.0),
    (0.0, -7.0, 0.6),
    (2.5, -6.5, 0.8),
    (-3.5, -10.0, 1.2),
    (1.0, -11.0, 0.5),
    (3.5, -12.0, 1.0),
    (-1.0, -14.0, 0.7),
    (0.0, -7.0, 0.5),
];

#[derive(Component, Debug)]
pub struct Crate;

/// Bare timber soaked through, against dry: about what the soil loses.
const TIMBER_POROSITY: f32 = 0.45;
/// Roughness under a full film of water, against dry (as on the grass).
const FILM_ROUGHNESS: f32 = 0.65;
/// What is left of a soaked surface's darkness when its film has gone
/// and only the ground is still wet: timber dries behind the film, ahead
/// of the soil.
const SOAK_SHARE: f32 = 0.6;
/// The least change in wetness worth writing a material for.
const WET_STEP: f32 = 0.01;

/// Gets wet: put it on an entity with a `StandardMaterial`. Entities that
/// share a material must share these values.
#[derive(Component, Clone, Copy, Debug)]
pub struct Wettable {
    /// The material's colour and roughness dry.
    pub dry_color: Color,
    pub dry_roughness: f32,
    /// The share of its albedo a soaked surface loses, 0 (paint, metal:
    /// water stays on top) to about 0.5 (bare timber, cloth).
    pub porosity: f32,
}

/// The colour and roughness of a wettable surface for the water on it.
fn wetted_values(surface: &Wettable, water: &SurfaceWater) -> (Color, f32) {
    let film = water.film.clamp(0.0, 1.0);
    let soaked = film.max(SOAK_SHARE * water.soak.clamp(0.0, 1.0));
    let keep = 1.0 - surface.porosity.clamp(0.0, 1.0) * soaked;
    let dry = surface.dry_color.to_linear();
    let color = LinearRgba::new(dry.red * keep, dry.green * keep, dry.blue * keep, dry.alpha);
    let roughness = surface.dry_roughness * (1.0 + (FILM_ROUGHNESS - 1.0) * film);
    (color.into(), roughness)
}

/// What the materials were last written for.
#[derive(Resource, Clone, Copy, Debug, Default)]
struct Wetted {
    film: f32,
    soak: f32,
    written: bool,
}

pub(super) struct PropsPlugin;

impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wetted>()
            .add_systems(OnEnter(AppState::InGame), spawn_crates)
            .add_systems(Update, wet_props);
    }
}

fn spawn_crates(
    mut commands: Commands,
    heightmap: Res<Heightmap>,
    spawn: Res<SpawnPoint>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let _span = crate::core::profile::span("world::props::spawn_crates");
    let timber = Wettable {
        dry_color: Color::srgb(0.62, 0.45, 0.28),
        dry_roughness: 0.8,
        porosity: TIMBER_POROSITY,
    };
    let material = materials.add(StandardMaterial {
        base_color: timber.dry_color,
        perceptual_roughness: timber.dry_roughness,
        ..default()
    });
    for (index, &(x, z, size)) in CRATES.iter().enumerate() {
        // Stacked crates (same x, z) start higher so they drop onto each other.
        let stack = CRATES[..index]
            .iter()
            .filter(|&&(px, pz, _)| px == x && pz == z)
            .map(|&(_, _, s)| s + 0.1)
            .sum::<f32>();
        // The crates stand round the spawn point.
        let (x, z) = (spawn.0.x + x, spawn.0.y + z);
        let y = heightmap.height_at(x, z) + size * 0.5 + 0.3 + stack;
        commands.spawn((
            Crate,
            timber,
            RainCover,
            Name::new(format!("Crate {index}")),
            RigidBody::Dynamic,
            Collider::cuboid(size, size, size),
            ColliderDensity(CRATE_DENSITY),
            GameLayer::dynamic(),
            TransformInterpolation,
            Mesh3d(meshes.add(Cuboid::from_length(size))),
            MeshMaterial3d(material.clone()),
            Transform::from_xyz(x, y, z),
        ));
    }
}

/// Darkens and glosses the materials of wettable props as the surfaces
/// get wet and dry. Materials are written only when the water has changed
/// enough to see, or a prop is new.
fn wet_props(
    water: Res<SurfaceWater>,
    mut wetted: ResMut<Wetted>,
    props: Query<(&Wettable, &MeshMaterial3d<StandardMaterial>)>,
    added: Query<(), Added<Wettable>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let changed =
        (water.film - wetted.film).abs() > WET_STEP || (water.soak - wetted.soak).abs() > WET_STEP;
    if wetted.written && !changed && added.is_empty() {
        return;
    }
    let mut done = Vec::new();
    for (surface, material) in &props {
        let id = material.id();
        if done.contains(&id) {
            continue;
        }
        done.push(id);
        let (color, roughness) = wetted_values(surface, &water);
        if let Some(mut material) = materials.get_mut(id) {
            material.base_color = color;
            material.perceptual_roughness = roughness;
        }
    }
    *wetted = Wetted {
        film: water.film,
        soak: water.soak,
        written: true,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timber_darkens_and_shines_when_wet() {
        let timber = Wettable {
            dry_color: Color::srgb(0.62, 0.45, 0.28),
            dry_roughness: 0.8,
            porosity: TIMBER_POROSITY,
        };
        let water = |film: f32, soak: f32| SurfaceWater {
            film,
            soak,
            ..default()
        };
        let luminance = |color: Color| color.to_linear().green;
        let (dry, dry_roughness) = wetted_values(&timber, &water(0.0, 0.0));
        assert!((luminance(dry) - luminance(timber.dry_color)).abs() < 1e-6);
        assert_eq!(dry_roughness, 0.8);
        let (wet, wet_roughness) = wetted_values(&timber, &water(1.0, 1.0));
        assert!((luminance(wet) / luminance(dry) - 0.55).abs() < 1e-4);
        assert!(wet_roughness < 0.6);
        // The film gone, the ground still soaked: darker than dry, matt.
        let (damp, damp_roughness) = wetted_values(&timber, &water(0.0, 1.0));
        assert!(luminance(damp) > luminance(wet) && luminance(damp) < luminance(dry));
        assert_eq!(damp_roughness, 0.8);
    }
}
