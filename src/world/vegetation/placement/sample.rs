/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A row of one plant of each kind in front of the spawn point. Temporary:
//! it lets the models and their surfaces be judged in the game's light
//! until the real placement stands.

use std::path::Path;

use bevy::{gltf::GltfAssetLabel, prelude::*};

use crate::{
    app::AppState,
    core::TextureQuality,
    world::{
        terrain::Heightmap,
        vegetation::{
            render::{PlantMaterial, PlantSurfaces, SurfaceAssets},
            species::SpeciesTable,
        },
    },
};

/// Species, age, then where it stands: x, z.
const STAND: [(&str, &str, f32, f32); 12] = [
    ("scots_pine", "mature", -56.0, -60.0),
    ("silver_birch", "mature", -40.0, -55.0),
    ("pedunculate_oak", "mature", -20.0, -62.0),
    ("black_alder", "mature", 2.0, -55.0),
    ("aspen", "mature", 18.0, -60.0),
    ("white_willow", "mature", 38.0, -58.0),
    ("hazel", "mature", -8.0, -32.0),
    ("common_reed", "mature", 6.0, -24.0),
    ("dead_weed", "mature", 3.0, -20.0),
    ("silver_birch", "young", -3.0, -16.0),
    ("silver_birch", "sapling", 1.5, -9.0),
    ("pedunculate_oak", "young", 12.0, -30.0),
];

pub struct SampleStandPlugin;

impl Plugin for SampleStandPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::InGame), spawn_stand);
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_stand(
    mut commands: Commands,
    heightmap: Res<Heightmap>,
    species: Res<SpeciesTable>,
    quality: Res<TextureQuality>,
    asset_server: Res<AssetServer>,
    mut surfaces: ResMut<PlantSurfaces>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PlantMaterial>>,
) {
    let mut assets = SurfaceAssets {
        quality: quality.0,
        asset_server: &asset_server,
        images: &mut images,
        materials: &mut materials,
    };
    let mut missing = 0;
    for (name, age, x, z) in STAND {
        let Some(kind) = species.get(name) else {
            missing += 1;
            continue;
        };
        let Some(path) = kind.model(age, 0) else {
            missing += 1;
            continue;
        };
        if !Path::new("assets").join(&path).exists() {
            missing += 1;
            continue;
        }
        // The near mesh: bark is its first primitive, leaves its second.
        let primitive = |primitive| {
            asset_server
                .load(GltfAssetLabel::Primitive { mesh: 0, primitive }.from_asset(path.clone()))
        };
        let bark = surfaces.bark(&kind.bark, &mut assets);
        let leaves = surfaces.leaf(&kind.leaf, &mut assets);
        commands
            .spawn((
                Name::new(format!("{name} {age}")),
                Transform::from_xyz(x, heightmap.height_at(x, z), z),
                Visibility::default(),
            ))
            .with_children(|plant| {
                plant.spawn((Mesh3d(primitive(0)), MeshMaterial3d(bark)));
                plant.spawn((Mesh3d(primitive(1)), MeshMaterial3d(leaves)));
            });
    }
    if missing > 0 {
        warn!(
            "{missing} plant models are missing under assets/models/vegetation; \
             build them with `cargo run -p gen_trees --release`"
        );
    }
}
