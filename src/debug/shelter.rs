/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A test shelter: `WORMWOOD_SHELTER=<x>,<z>` stands an open-sided roof on
//! four posts at that place, to check that rain stops under cover
//! (`weather::precipitation::occlusion`) and that it sounds sheltered
//! there. Buildings come in a later stage.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    app::AppState,
    physics::{GameLayer, MadeOf, Material},
    weather::precipitation::occlusion::RainCover,
    world::terrain::Heightmap,
};

const ENV_VAR: &str = "WORMWOOD_SHELTER";
/// Roof: width (X), depth (Z), thickness and height of its underside over
/// the ground at its centre, metres.
const ROOF: Vec3 = Vec3::new(5.0, 0.12, 4.0);
const ROOF_HEIGHT: f32 = 2.4;
const POST: f32 = 0.12;

#[derive(Resource, Clone, Copy, Debug)]
struct ShelterAt(Vec2);

pub(super) fn build(app: &mut App) {
    let Ok(at) = std::env::var(ENV_VAR) else {
        return;
    };
    let parsed: Vec<f32> = at
        .split(',')
        .map(|part| part.trim().parse::<f32>())
        .collect::<Result<_, _>>()
        .unwrap_or_else(|_| panic!("{ENV_VAR} must be <x>,<z>, got {at:?}"));
    let [x, z] = parsed[..] else {
        panic!("{ENV_VAR} must be <x>,<z>, got {at:?}");
    };
    app.insert_resource(ShelterAt(Vec2::new(x, z)))
        .add_systems(OnEnter(AppState::InGame), spawn);
}

fn spawn(
    mut commands: Commands,
    at: Res<ShelterAt>,
    heightmap: Res<Heightmap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let _span = crate::core::profile::span("debug::shelter::spawn");
    let ground = heightmap.height_at(at.0.x, at.0.y);
    let roof_y = ground + ROOF_HEIGHT + 0.5 * ROOF.y;
    // Weathered sheet metal and grey timber.
    let roof_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.33, 0.34),
        perceptual_roughness: 0.6,
        metallic: 0.6,
        ..default()
    });
    let post_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.36, 0.33, 0.29),
        perceptual_roughness: 0.9,
        ..default()
    });
    commands.spawn((
        Name::new("Test shelter roof"),
        MadeOf(Material::SoftWood),
        RainCover,
        RigidBody::Static,
        Collider::cuboid(ROOF.x, ROOF.y, ROOF.z),
        GameLayer::terrain(),
        Mesh3d(meshes.add(Cuboid::new(ROOF.x, ROOF.y, ROOF.z))),
        MeshMaterial3d(roof_material),
        Transform::from_xyz(at.0.x, roof_y, at.0.y),
    ));
    let post_mesh = meshes.add(Cuboid::new(POST, 1.0, POST));
    for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let x = at.0.x + sx * (0.5 * ROOF.x - 0.2);
        let z = at.0.y + sz * (0.5 * ROOF.z - 0.2);
        let foot = heightmap.height_at(x, z) - 0.2;
        let height = roof_y - foot;
        commands.spawn((
            Name::new("Test shelter post"),
            MadeOf(Material::SoftWood),
            RigidBody::Static,
            Collider::cuboid(POST, height, POST),
            GameLayer::terrain(),
            Mesh3d(post_mesh.clone()),
            MeshMaterial3d(post_material.clone()),
            Transform::from_xyz(x, foot + 0.5 * height, z).with_scale(Vec3::new(1.0, height, 1.0)),
        ));
    }
    info!("test shelter at {}, {}", at.0.x, at.0.y);
}
