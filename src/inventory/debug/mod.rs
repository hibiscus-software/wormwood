/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Items tab of the debug panel (`debug::panel`): a list of every
//! definition and finish, and of the weapons that come put together
//! (`fitting::Builds`). A click puts one on the ground in front of the
//! first holder; the filter narrows the list.

use std::fmt::Write;

use bevy::prelude::*;
use bevy_mod_imgui::ImguiContext;

use crate::{
    debug::panel::{self, PanelSystems},
    input::OpenPanel,
};

use super::{
    defs::{Category, Fluid},
    defs::{DefId, Definitions},
    fitting::{Builds, assemble},
    instance::{Contents, Items, Location},
    world::{HolderPose, Rules, WorldItemSystems, WorldItems, lay_in_world, spawn_in_world},
};

/// The state a thing is spawned in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Made {
    /// As it is made: new, a battery charged, a can empty.
    New,
    /// A can full of this.
    Full(Fluid),
    /// A battery nearly flat.
    Flat,
    /// A part half worn out.
    Worn,
    /// Rounds: a full stack of them.
    Stack,
}

/// A flat battery's charge and a worn part's condition.
const FLAT: f32 = 0.05;
const WORN: f32 = 40.0;

/// The range kit's magazine, its load and its carton.
const RANGE_KIT: [&str; 3] = [
    "MAG_MAGPUL_PMAG_30_AR_M4_GEN_M3_BLK",
    "AMMO_556X45_M855",
    "AMMOBOX_556X45_M855_250",
];

/// One thing that can be spawned.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    /// A definition, one of its finishes and the state it comes in.
    Item(DefId, u8, Made),
    /// A weapon put together, by its place among the builds.
    Build(usize),
    /// What a trip to the range wants: the first build, four loaded
    /// magazines and a carton of two hundred and fifty (handoff W4).
    RangeKit,
}

/// What can be spawned.
#[derive(Resource, Default)]
struct SpawnList(Vec<Row>);

/// How many have been spawned.
#[derive(Resource, Default)]
struct Spawned(u32);

pub(super) fn build(app: &mut App) {
    app.init_resource::<Spawned>()
        .init_resource::<SpawnList>()
        .add_systems(Startup, list)
        .add_systems(
            Update,
            draw.in_set(PanelSystems::Tabs).before(WorldItemSystems),
        );
}

/// Every definition, once for each finish whose files are there.
fn list(defs: Res<Definitions>, builds: Res<Builds>, mut rows: ResMut<SpawnList>) {
    for (id, def) in defs.iter() {
        if def.ammo.is_some() {
            rows.0.push(Row::Item(id, 0, Made::Stack));
        } else if def.finishes.is_empty() {
            rows.0.push(Row::Item(id, 0, Made::New));
        }
        // A container: empty, and full of each thing it takes.
        for (fluid, _) in def.holds.iter().flat_map(|holds| &holds.fluids) {
            rows.0.push(Row::Item(id, 0, Made::Full(*fluid)));
        }
        if def.charged {
            rows.0.push(Row::Item(id, 0, Made::Flat));
        }
        if def.category == Category::Part {
            rows.0.push(Row::Item(id, 0, Made::Worn));
        }
        for (finish, _) in def
            .finishes
            .iter()
            .enumerate()
            .filter(|(_, finish)| finish.present)
        {
            rows.0.push(Row::Item(id, finish as u8, Made::New));
        }
    }
    rows.0.extend((0..builds.0.len()).map(Row::Build));
    if !builds.0.is_empty() && RANGE_KIT.iter().all(|id| defs.find(id).is_some()) {
        rows.0.push(Row::RangeKit);
    }
}

/// What a row is called in the list.
fn label(row: &Row, defs: &Definitions, builds: &Builds) -> String {
    let (def, finish, made) = match row {
        Row::Item(def, finish, made) => (defs.get(*def), finish, made),
        Row::Build(build) => {
            let build = &builds.0[*build];
            let parts = build.parts.len() + 1;
            return format!("{:<24} {parts} parts, put together", build.name);
        }
        Row::RangeKit => {
            return format!("{:<24} rifle, four loaded magazines, 250 M855", "Range kit");
        }
    };
    let mut out = format!("{:<24} {}", def.id, def.name);
    if let Some(finish) = def.finish_name(*finish) {
        let _ = write!(out, " / {finish}");
    }
    match (made, &def.holds) {
        (Made::Full(fluid), _) => {
            let _ = write!(out, " / full of {}", fluid.name());
        }
        (Made::New, Some(_)) => out.push_str(" / empty"),
        (Made::Flat, _) => out.push_str(" / flat"),
        (Made::Worn, _) => out.push_str(" / worn"),
        (Made::Stack, _) => out.push_str(" / stack of 60"),
        (Made::New, None) => {}
    }
    out
}

/// The Items tab: every thing that can be spawned; a click lays one on
/// the ground in front of the player.
#[allow(clippy::too_many_arguments)]
fn draw(
    mut context: NonSendMut<ImguiContext>,
    open: Res<OpenPanel>,
    rows: Res<SpawnList>,
    (defs, builds): (Res<Definitions>, Res<Builds>),
    rules: Res<Rules>,
    mut spawned: ResMut<Spawned>,
    mut items: ResMut<Items>,
    mut world: ResMut<WorldItems>,
    holders: Query<&HolderPose>,
    mut filter: Local<String>,
) {
    let mut clicked = None;
    panel::tab(&mut context, &open, OpenPanel::Spawn, |ui| {
        ui.text("Click a row to lay it on the ground in front of you.");
        ui.input_text("Filter", &mut filter).build();
        ui.text(format!(
            "{} spawned, {} items in the game",
            spawned.0,
            items.len()
        ));
        ui.separator();
        if rows.0.is_empty() {
            ui.text_disabled("no item definitions");
        }
        let wanted = filter.to_lowercase();
        ui.child_window("rows").build(|| {
            for (at, row) in rows.0.iter().enumerate() {
                let label = label(row, &defs, &builds);
                if !wanted.is_empty() && !label.to_lowercase().contains(&wanted) {
                    continue;
                }
                let _id = ui.push_id_usize(at);
                if ui.selectable(&label) {
                    clicked = Some(*row);
                }
            }
        });
    });
    let (Some(row), Some(pose)) = (clicked, holders.iter().next()) else {
        return;
    };
    let facing = Quat::from_rotation_y(pose.yaw);
    let at = pose.chest + facing * Vec3::NEG_Z * rules.drop_ahead - Vec3::Y * rules.drop_below;
    let at = Transform::from_translation(at).with_rotation(facing);
    let (def, finish, made) = match row {
        Row::Item(def, finish, made) => (def, finish, made),
        Row::Build(build) => {
            let build = &builds.0[build];
            let root = assemble(&mut items, &defs, build, Location::World);
            lay_in_world(&mut world, root, at);
            spawned.0 += 1;
            info!("inventory: spawned {}", build.name);
            return;
        }
        Row::RangeKit => {
            let root = assemble(&mut items, &defs, &builds.0[0], Location::World);
            lay_in_world(&mut world, root, at);
            let [magazine, load, carton] = RANGE_KIT.map(|id| defs.find(id));
            let (Some(magazine), Some(load), Some(carton)) = (magazine, load, carton) else {
                return;
            };
            // Laid out in a row to the right of the rifle.
            let beside = |step: f32| {
                let mut at = at;
                at.translation += facing * Vec3::X * (0.25 + 0.12 * step);
                at
            };
            for step in 0..4 {
                let id = spawn_in_world(
                    &mut items,
                    &mut world,
                    &defs,
                    magazine,
                    0,
                    beside(step as f32),
                );
                let holds = defs
                    .get(magazine)
                    .magazine
                    .as_ref()
                    .map_or(0, |m| m.capacity);
                items.fill_magazine(id, load, holds);
            }
            spawn_in_world(&mut items, &mut world, &defs, carton, 0, beside(5.0));
            spawned.0 += 6;
            info!("inventory: spawned the range kit");
            return;
        }
    };
    let id = spawn_in_world(&mut items, &mut world, &defs, def, finish, at);
    match (made, &defs.get(def).holds) {
        (Made::Full(fluid), Some(holds)) => {
            let litres = holds.litres;
            items.set_contents(&defs, id, Some(Contents { fluid, litres }));
        }
        (Made::Flat, _) => {
            items.set_power(id, FLAT);
        }
        (Made::Worn, _) => items.set_condition(id, WORN),
        (Made::Stack, _) => items.fill_stack(&defs, id),
        _ => {}
    }
    spawned.0 += 1;
    info!("inventory: spawned {}", defs.get(def).id);
}
