/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A row of one plant of each kind in front of the spawn point. Temporary:
//! it lets the models and their surfaces be judged in the game's light
//! until the real placement stands.

use bevy::prelude::*;

use crate::{
    app::AppState,
    world::{terrain::Heightmap, vegetation::render::PlantSpawner},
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

fn spawn_stand(mut commands: Commands, heightmap: Res<Heightmap>, mut plants: PlantSpawner) {
    let mut missing = 0;
    for (name, age, x, z) in STAND {
        let at = Transform::from_xyz(x, heightmap.height_at(x, z), z);
        if plants.spawn(&mut commands, name, age, 0, at).is_none() {
            missing += 1;
        }
    }
    if missing > 0 {
        warn!(
            "{missing} plant models are missing under assets/models/vegetation; \
             build them with `cargo run -p gen_trees --release`"
        );
    }
}
