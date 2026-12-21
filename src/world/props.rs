/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Dynamic props. For now a handful of crates near the spawn point that prove
//! the player and physics interact.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::terrain::Heightmap;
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

pub(super) struct PropsPlugin;

impl Plugin for PropsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::InGame), spawn_crates);
    }
}

fn spawn_crates(
    mut commands: Commands,
    heightmap: Res<Heightmap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.62, 0.45, 0.28),
        perceptual_roughness: 0.8,
        ..default()
    });
    for (index, &(x, z, size)) in CRATES.iter().enumerate() {
        // Stacked crates (same x, z) start higher so they drop onto each other.
        let stack = CRATES[..index]
            .iter()
            .filter(|&&(px, pz, _)| px == x && pz == z)
            .map(|&(_, _, s)| s + 0.1)
            .sum::<f32>();
        let y = heightmap.height_at(x, z) + size * 0.5 + 0.3 + stack;
        commands.spawn((
            Crate,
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
