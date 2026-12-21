/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A row of one plant of each kind in front of the spawn point, with plain
//! placeholder materials. Temporary: it shows that the generated models
//! load and lets their habit be judged in the game's light.

use std::path::Path;

use bevy::{gltf::GltfAssetLabel, prelude::*, render::render_resource::Face};

use crate::{app::AppState, world::terrain::Heightmap};

/// Model (under `assets/`), then where it stands: x, z.
const STAND: [(&str, f32, f32); 9] = [
    ("scots_pine/scots_pine_mature_00", -56.0, -60.0),
    ("silver_birch/silver_birch_mature_00", -40.0, -55.0),
    ("pedunculate_oak/pedunculate_oak_mature_00", -20.0, -62.0),
    ("black_alder/black_alder_mature_00", 2.0, -55.0),
    ("aspen/aspen_mature_00", 18.0, -60.0),
    ("white_willow/white_willow_mature_00", 38.0, -58.0),
    ("hazel/hazel_mature_00", -8.0, -32.0),
    ("common_reed/common_reed_mature_00", 6.0, -24.0),
    ("dead_weed/dead_weed_mature_00", 3.0, -20.0),
];

pub struct SampleStandPlugin;

impl Plugin for SampleStandPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::InGame), spawn_stand);
    }
}

fn spawn_stand(
    mut commands: Commands,
    heightmap: Res<Heightmap>,
    asset_server: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Placeholders in the art direction's palette until the scans are in.
    let bark = materials.add(StandardMaterial {
        base_color: Color::srgb(0.23, 0.2, 0.17),
        perceptual_roughness: 0.9,
        ..default()
    });
    let leaves = materials.add(StandardMaterial {
        base_color: Color::srgb(0.33, 0.33, 0.14),
        perceptual_roughness: 0.6,
        double_sided: true,
        cull_mode: None::<Face>,
        ..default()
    });

    let mut missing = 0;
    for (model, x, z) in STAND {
        let path = format!("models/vegetation/{model}.glb");
        if !Path::new("assets").join(&path).exists() {
            missing += 1;
            continue;
        }
        // The near mesh: bark is its first primitive, leaves its second.
        let primitive = |primitive| {
            asset_server
                .load(GltfAssetLabel::Primitive { mesh: 0, primitive }.from_asset(path.clone()))
        };
        commands
            .spawn((
                Name::new(model),
                Transform::from_xyz(x, heightmap.height_at(x, z), z),
                Visibility::default(),
            ))
            .with_children(|plant| {
                plant.spawn((Mesh3d(primitive(0)), MeshMaterial3d(bark.clone())));
                plant.spawn((Mesh3d(primitive(1)), MeshMaterial3d(leaves.clone())));
            });
    }
    if missing > 0 {
        warn!(
            "{missing} plant models are missing under assets/models/vegetation; \
             build them with `cargo run -p gen_trees --release`"
        );
    }
}
