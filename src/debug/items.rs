/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! `WORMWOOD_ITEMS=<ID>[:<finish>][,<ID>...]` puts the listed items on the
//! ground in a row in front of the player when the game starts, for
//! captures and films: `GEAR_PACK_BB102:4,MED_DRESS_GAUZE`. A finish is its
//! place in the definition's list. `build=<name>[/<state>=<value>...]` is
//! a weapon put together (`assets/data/weapon_builds.ron`) with those of
//! its states set: `build=BRN-180 default/hinge=1`. More than seven
//! things are laid in rows, one behind the other.

use bevy::prelude::*;

use crate::{
    app::{AppState, play_begun},
    inventory::{
        Definitions, Items,
        fitting::{Builds, assemble, preset},
        instance::Location,
        world::{HolderPose, Rules, WorldItemSystems, WorldItems, lay_in_world, spawn_in_world},
    },
};

const ENV_VAR: &str = "WORMWOOD_ITEMS";

/// Metres between one item of the row and the next, how many are in a
/// row, and how far one row is behind the last.
const SPACING: f32 = 0.4;
const ROW: usize = 7;
const ROW_DEPTH: f32 = 0.38;
/// What an entry that is a build begins with.
const BUILD: &str = "build=";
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
    (defs, builds): (Res<Definitions>, Res<Builds>),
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
    let count = wanted.items.len();
    for (at, (id, finish)) in wanted.items.iter().enumerate() {
        let in_row = count.min(ROW) as f32;
        let aside = ((at % ROW) as f32 - (in_row - 1.0) * 0.5) * SPACING;
        let ahead = rules.drop_ahead + (at / ROW) as f32 * ROW_DEPTH;
        let place = holder.chest + facing * Vec3::new(aside, -rules.drop_below, -ahead);
        let place = Transform::from_translation(place).with_rotation(facing);
        if let Some(build) = id.strip_prefix(BUILD) {
            let mut settings = build.split('/');
            let name = settings.next().unwrap_or_default();
            let build = builds
                .0
                .iter()
                .find(|build| build.name == name)
                .unwrap_or_else(|| panic!("{ENV_VAR}: there is no build {name}"));
            let root = assemble(&mut items, &defs, build, Location::World);
            for setting in settings {
                let set = setting.split_once('=').and_then(|(state, value)| {
                    Some(preset(&mut items, &defs, root, state, value.parse().ok()?))
                });
                assert!(set == Some(true), "{ENV_VAR}: {name} has no {setting}");
            }
            lay_in_world(&mut world, root, place);
            continue;
        }
        let def = defs
            .find(id)
            .unwrap_or_else(|| panic!("{ENV_VAR}: there is no item {id}"));
        spawn_in_world(&mut items, &mut world, &defs, def, *finish, place);
    }
    commands.remove_resource::<Wanted>();
}
