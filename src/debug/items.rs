/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! `WORMWOOD_ITEMS=<ID>[:<finish>][,<ID>...]` puts the listed items on the
//! ground in a row in front of the player when the game starts, for
//! captures and films: `GEAR_PACK_BB102:4,MED_DRESS_GAUZE`. A finish is its
//! place in the definition's list.

use bevy::prelude::*;

use crate::{
    app::{AppState, play_begun},
    inventory::{
        Definitions, Items,
        world::{HolderPose, Rules, WorldItemSystems, WorldItems, spawn_in_world},
    },
};

const ENV_VAR: &str = "WORMWOOD_ITEMS";

/// Metres between one item of the row and the next.
const SPACING: f32 = 0.45;
/// Frames in game before the row is laid, so the player stands where it
/// will stand.
const SETTLE_FRAMES: u32 = 30;

#[derive(Resource)]
struct Wanted {
    items: Vec<(String, u8)>,
    frame: u32,
}

pub(super) fn build(app: &mut App) {
    let Ok(list) = std::env::var(ENV_VAR) else {
        return;
    };
    let items = list
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| match entry.split_once(':') {
            Some((id, finish)) => (
                id.to_owned(),
                finish
                    .parse()
                    .unwrap_or_else(|_| panic!("{ENV_VAR}: {entry:?} has no such finish")),
            ),
            None => (entry.to_owned(), 0),
        })
        .collect();
    app.insert_resource(Wanted { items, frame: 0 }).add_systems(
        Update,
        lay_out
            .before(WorldItemSystems)
            .run_if(in_state(AppState::InGame))
            .run_if(play_begun)
            .run_if(resource_exists::<Wanted>),
    );
}

fn lay_out(
    mut commands: Commands,
    mut wanted: ResMut<Wanted>,
    defs: Res<Definitions>,
    rules: Res<Rules>,
    mut items: ResMut<Items>,
    mut world: ResMut<WorldItems>,
    holder: Single<&HolderPose>,
) {
    wanted.frame += 1;
    if wanted.frame < SETTLE_FRAMES {
        return;
    }
    let facing = Quat::from_rotation_y(holder.yaw);
    let count = wanted.items.len() as f32;
    for (at, (id, finish)) in wanted.items.iter().enumerate() {
        let def = defs
            .find(id)
            .unwrap_or_else(|| panic!("{ENV_VAR}: there is no item {id}"));
        let aside = (at as f32 - (count - 1.0) * 0.5) * SPACING;
        let place = holder.chest + facing * Vec3::new(aside, -rules.drop_below, -rules.drop_ahead);
        spawn_in_world(
            &mut items,
            &mut world,
            &defs,
            def,
            *finish,
            Transform::from_translation(place).with_rotation(facing),
        );
    }
    commands.remove_resource::<Wanted>();
}
