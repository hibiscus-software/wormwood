/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The spawn panel (F8): a list of every definition and finish, and of
//! the weapons that come put together (`fitting::Builds`). Up and
//! down choose, Enter puts one on the ground in front of the first holder.
//! It shares the arrow keys with the other debug panels, so only one is
//! open at a time.

use std::fmt::Write;

use bevy::prelude::*;

use crate::input::{Actions, OpenPanel};

use super::{
    defs::{Category, Fluid},
    defs::{DefId, Definitions},
    fitting::{Builds, assemble},
    instance::{Contents, Items, Location},
    world::{HolderPose, Rules, WorldItemSystems, WorldItems, lay_in_world, spawn_in_world},
};

/// Held arrows repeat after this delay, at this interval (seconds).
const REPEAT_DELAY: f32 = 0.35;
const REPEAT_INTERVAL: f32 = 0.05;

#[derive(Component)]
struct SpawnPanel;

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
}

/// A flat battery's charge and a worn part's condition.
const FLAT: f32 = 0.05;
const WORN: f32 = 40.0;

/// One thing that can be spawned.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    /// A definition, one of its finishes and the state it comes in.
    Item(DefId, u8, Made),
    /// A weapon put together, by its place among the builds.
    Build(usize),
}

/// What can be spawned.
#[derive(Resource, Default)]
struct SpawnList(Vec<Row>);

#[derive(Resource, Default)]
struct PanelCursor {
    row: usize,
    held: i32,
    held_for: f32,
    repeat: f32,
    /// How many have been spawned, to tell the panel there was one.
    spawned: u32,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<PanelCursor>()
        .init_resource::<SpawnList>()
        .add_systems(Startup, (spawn_panel, list))
        .add_systems(
            Update,
            (toggle_panel, steer, show_panel)
                .chain()
                .before(WorldItemSystems),
        );
}

/// Every definition, once for each finish whose files are there.
fn list(defs: Res<Definitions>, builds: Res<Builds>, mut rows: ResMut<SpawnList>) {
    for (id, def) in defs.iter() {
        if def.finishes.is_empty() {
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
}

fn spawn_panel(mut commands: Commands) {
    commands
        .spawn((
            Name::new("Spawn panel"),
            Node {
                position_type: PositionType::Absolute,
                top: px(80.0),
                right: px(8.0),
                padding: px(6.0).all(),
                border_radius: BorderRadius::all(px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            Visibility::Hidden,
            GlobalZIndex(200),
            SpawnPanel,
        ))
        .with_child((
            Text::default(),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
}

/// The panels share the arrow keys, so only one is open at a time.
fn toggle_panel(
    actions: Res<Actions>,
    mut open: ResMut<OpenPanel>,
    mut panel: Single<&mut Visibility, With<SpawnPanel>>,
) {
    if actions.toggle_spawn_panel {
        *open = match *open {
            OpenPanel::Spawn => OpenPanel::None,
            _ => OpenPanel::Spawn,
        };
    }
    let wanted = match *open {
        OpenPanel::Spawn => Visibility::Visible,
        _ => Visibility::Hidden,
    };
    if **panel != wanted {
        **panel = wanted;
    }
}

/// Up or down presses this frame, with a held key repeating.
fn presses(cursor: &mut PanelCursor, axis: i32, dt: f32) -> i32 {
    if axis != cursor.held {
        cursor.held = axis;
        cursor.held_for = 0.0;
        cursor.repeat = 0.0;
        return axis;
    }
    if axis == 0 {
        return 0;
    }
    cursor.held_for += dt;
    if cursor.held_for < REPEAT_DELAY {
        return 0;
    }
    cursor.repeat += dt;
    if cursor.repeat >= REPEAT_INTERVAL {
        cursor.repeat = 0.0;
        return axis;
    }
    0
}

#[allow(clippy::too_many_arguments)]
fn steer(
    time: Res<Time<Real>>,
    actions: Res<Actions>,
    open: Res<OpenPanel>,
    rows: Res<SpawnList>,
    (defs, builds): (Res<Definitions>, Res<Builds>),
    rules: Res<Rules>,
    mut cursor: ResMut<PanelCursor>,
    mut items: ResMut<Items>,
    mut world: ResMut<WorldItems>,
    holders: Query<&HolderPose>,
) {
    if *open != OpenPanel::Spawn || rows.0.is_empty() {
        return;
    }
    let press = presses(&mut cursor, actions.panel_axis.y, time.delta_secs());
    if press != 0 {
        cursor.row = (cursor.row as i32 - press).rem_euclid(rows.0.len() as i32) as usize;
    }
    if !actions.panel_accept {
        return;
    }
    let Some(pose) = holders.iter().next() else {
        return;
    };
    let facing = Quat::from_rotation_y(pose.yaw);
    let at = pose.chest + facing * Vec3::NEG_Z * rules.drop_ahead - Vec3::Y * rules.drop_below;
    let at = Transform::from_translation(at).with_rotation(facing);
    let (def, finish, made) = match rows.0[cursor.row] {
        Row::Item(def, finish, made) => (def, finish, made),
        Row::Build(build) => {
            let build = &builds.0[build];
            let root = assemble(&mut items, &defs, build, Location::World);
            lay_in_world(&mut world, root, at);
            cursor.spawned += 1;
            info!("inventory: spawned {}", build.name);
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
        _ => {}
    }
    cursor.spawned += 1;
    info!("inventory: spawned {}", defs.get(def).id);
}

fn show_panel(
    open: Res<OpenPanel>,
    rows: Res<SpawnList>,
    (defs, builds): (Res<Definitions>, Res<Builds>),
    cursor: Res<PanelCursor>,
    items: Res<Items>,
    panel: Single<&Children, With<SpawnPanel>>,
    mut texts: Query<&mut Text>,
) {
    if *open != OpenPanel::Spawn || !(cursor.is_changed() || open.is_changed()) {
        return;
    }
    let Some(mut text) = panel.first().and_then(|child| texts.get_mut(*child).ok()) else {
        return;
    };
    let mut out = String::from("Spawn item (F8)   Up/Down choose   Enter spawn\n");
    for (at, row) in rows.0.iter().enumerate() {
        let mark = if at == cursor.row { '>' } else { ' ' };
        let (def, finish, made) = match row {
            Row::Item(def, finish, made) => (defs.get(*def), finish, made),
            Row::Build(build) => {
                let build = &builds.0[*build];
                let parts = build.parts.len() + 1;
                let _ = writeln!(out, "{mark} {:<24} {parts} parts, put together", build.name);
                continue;
            }
        };
        let _ = write!(out, "{mark} {:<24} {}", def.id, def.name);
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
            (Made::New, None) => {}
        }
        out.push('\n');
    }
    if rows.0.is_empty() {
        out.push_str("  no item definitions\n");
    }
    let _ = write!(
        out,
        "{} spawned, {} items in the game",
        cursor.spawned,
        items.len()
    );
    text.0 = out;
}
