/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The weapon panel (F11): everything that moves on the weapon in the
//! player's hands, or the nearest one within reach, with a row for each
//! move it can make now. Up and down choose, Enter does it. "Cycle all"
//! runs every state through its values and back and every cycle, one
//! after another; "Contact points" draws where the hands go
//! (`inventory::model::contacts`) as small labelled axes: red +X, green
//! +Y (out of the surface), blue +Z (the way the fingers point).
//!
//! It shares the arrow keys with the other debug panels, so only one is
//! open at a time. This is how the clips are checked until hands and
//! firing exist.
//!
//! `WORMWOOD_WEAPON_PANEL=<1|contacts>` starts the game with the panel
//! open (and the contact points drawn), for captures, whose keys are
//! held still.

use std::{collections::VecDeque, fmt::Write};

use bevy::{color::palettes::css, prelude::*};

use super::{WeaponPartMoved, WeaponSystems, cycle};
use crate::{
    input::{Actions, OpenPanel},
    inventory::{
        Definitions, Items, fitting,
        instance::{Holder, ItemId, Location},
        model::{Assembly, PlayCycle, Spec, contacts},
        storage::Ground,
        world::WorldItem,
    },
    player::{Player, PlayerCamera},
};

/// Held arrows repeat after this delay, at this interval (seconds).
const REPEAT_DELAY: f32 = 0.35;
const REPEAT_INTERVAL: f32 = 0.08;
/// Seconds between the steps of "cycle all": longer than the longest
/// clip.
const STEP_SECONDS: f32 = 0.75;
/// How long each axis of a contact point is drawn, metres.
const AXIS: f32 = 0.025;
/// The most contact points that are named on the screen.
const LABELS: usize = 32;

/// The lines of the contact points; drawn over the weapon.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct ContactGizmos;

#[derive(Component)]
struct WeaponPanel;

/// The name of one contact point, kept over it on the screen.
#[derive(Component)]
struct ContactLabel(usize);

/// One thing the panel can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    /// Put a state of an instance to a value.
    Move(ItemId, u8, u8),
    /// Play a cycle of an instance.
    Cycle(ItemId, u8),
    All,
    Contacts,
}

const ENV_VAR: &str = "WORMWOOD_WEAPON_PANEL";

#[derive(Resource, Default)]
struct Panel {
    row: usize,
    held: i32,
    held_for: f32,
    repeat: f32,
    /// The weapon the panel is on.
    weapon: Option<ItemId>,
    /// What the last thing done came to.
    said: String,
    /// "Cycle all": what is still to be done, and the seconds to the
    /// next of it.
    steps: VecDeque<Row>,
    wait: f32,
    contacts: bool,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Panel>()
        .init_gizmo_group::<ContactGizmos>()
        .add_systems(Startup, (spawn_panel, set_up_gizmos, open_as_asked))
        .add_systems(
            Update,
            (toggle_panel, choose, steer, show_panel, draw_contacts)
                .chain()
                .before(WeaponSystems),
        );
}

/// Opens the panel as the environment asks.
fn open_as_asked(mut open: ResMut<OpenPanel>, mut panel: ResMut<Panel>) {
    if let Ok(asked) = std::env::var(ENV_VAR) {
        *open = OpenPanel::Weapon;
        panel.contacts = asked == "contacts";
    }
}

fn set_up_gizmos(mut store: ResMut<GizmoConfigStore>) {
    let config = store.config_mut::<ContactGizmos>().0;
    // In front of the part they are on.
    config.depth_bias = -1.0;
    config.line.width = 2.0;
}

fn spawn_panel(mut commands: Commands) {
    commands
        .spawn((
            Name::new("Weapon panel"),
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
            WeaponPanel,
        ))
        .with_child((
            Text::default(),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
    for index in 0..LABELS {
        commands.spawn((
            Name::new("Contact label"),
            ContactLabel(index),
            Text::default(),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(Color::WHITE),
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            Visibility::Hidden,
            GlobalZIndex(199),
        ));
    }
}

/// The panels share the arrow keys, so only one is open at a time.
fn toggle_panel(
    actions: Res<Actions>,
    mut open: ResMut<OpenPanel>,
    mut panel: Single<&mut Visibility, With<WeaponPanel>>,
) {
    if actions.toggle_weapon_panel {
        *open = match *open {
            OpenPanel::Weapon => OpenPanel::None,
            _ => OpenPanel::Weapon,
        };
    }
    let wanted = match *open {
        OpenPanel::Weapon => Visibility::Visible,
        _ => Visibility::Hidden,
    };
    if **panel != wanted {
        **panel = wanted;
    }
}

/// The weapon the panel is on: what the player has in both hands if it is
/// put together from parts, else the nearest such thing within reach.
fn choose(
    open: Res<OpenPanel>,
    items: Res<Items>,
    defs: Res<Definitions>,
    mut panel: ResMut<Panel>,
    player: Single<(&Holder, &Ground, &GlobalTransform), With<Player>>,
    lying: Query<(&WorldItem, &GlobalTransform)>,
) {
    if *open != OpenPanel::Weapon && !panel.contacts {
        return;
    }
    let (holder, ground, at) = *player;
    let assembles = |id: ItemId| {
        items
            .get(id)
            .is_some_and(|item| defs.get(item.def).assembles())
    };
    let held = items.in_hands(*holder).filter(|id| assembles(*id));
    let near = || {
        lying
            .iter()
            .filter(|(item, _)| ground.contains(item.0) && assembles(item.0))
            .map(|(item, place)| (place.translation().distance(at.translation()), item.0))
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, id)| id)
    };
    // The one it is on is kept while it is still there to be had.
    let kept = panel.weapon.filter(|id| {
        Some(*id) == held
            || (held.is_none()
                && ground.contains(*id)
                && items
                    .get(*id)
                    .is_some_and(|item| item.loc == Location::World))
    });
    let weapon = held.or(kept).or_else(near);
    if panel.weapon != weapon {
        panel.weapon = weapon;
        panel.row = 0;
        panel.steps.clear();
    }
}

/// The rows of the panel for a weapon as it is now.
fn rows(items: &Items, defs: &Definitions, weapon: Option<ItemId>) -> Vec<Row> {
    let mut rows = Vec::new();
    for part in weapon
        .map(|weapon| fitting::parts(items, defs, weapon))
        .unwrap_or_default()
    {
        let Some(item) = items.get(part) else {
            continue;
        };
        let def = defs.get(item.def);
        for (state, (state_def, now)) in def.states().iter().zip(&item.states).enumerate() {
            for value in (0..state_def.values.len() as u8).filter(|value| value != now) {
                rows.push(Row::Move(part, state as u8, value));
            }
        }
        rows.extend((0..def.cycles().len() as u8).map(|cycle| Row::Cycle(part, cycle)));
    }
    rows.push(Row::All);
    rows.push(Row::Contacts);
    rows
}

/// Every state of the weapon through its values and back to rest, and
/// every cycle, with whatever a cycle leaves moved put back after it.
fn all_steps(items: &Items, defs: &Definitions, weapon: ItemId) -> VecDeque<Row> {
    let mut steps = VecDeque::new();
    for part in fitting::parts(items, defs, weapon) {
        let Some(item) = items.get(part) else {
            continue;
        };
        let def = defs.get(item.def);
        for (state, state_def) in def.states().iter().enumerate() {
            for value in 1..state_def.values.len() as u8 {
                steps.push_back(Row::Move(part, state as u8, value));
            }
            steps.push_back(Row::Move(part, state as u8, 0));
        }
        for (cycle, cycle_def) in def.cycles().iter().enumerate() {
            steps.push_back(Row::Cycle(part, cycle as u8));
            for (state, _) in &cycle_def.sets {
                if let Some(state) = def.state(state) {
                    steps.push_back(Row::Move(part, state, 0));
                }
            }
        }
    }
    steps
}

/// Up or down presses this frame, with a held key repeating.
fn presses(panel: &mut Panel, axis: i32, dt: f32) -> i32 {
    if axis != panel.held {
        panel.held = axis;
        panel.held_for = 0.0;
        panel.repeat = 0.0;
        return axis;
    }
    if axis == 0 {
        return 0;
    }
    panel.held_for += dt;
    if panel.held_for < REPEAT_DELAY {
        return 0;
    }
    panel.repeat += dt;
    if panel.repeat >= REPEAT_INTERVAL {
        panel.repeat = 0.0;
        return axis;
    }
    0
}

#[allow(clippy::too_many_arguments)]
fn steer(
    time: Res<Time<Real>>,
    actions: Res<Actions>,
    open: Res<OpenPanel>,
    defs: Res<Definitions>,
    mut panel: ResMut<Panel>,
    mut items: ResMut<Items>,
    mut player: Single<(&Holder, &mut Ground), With<Player>>,
    mut told: (MessageWriter<PlayCycle>, MessageWriter<WeaponPartMoved>),
) {
    let dt = time.delta_secs();
    let (holder, ground) = &mut *player;
    let mut todo = None;
    // "Cycle all" goes on whether or not the panel is looked at.
    if !panel.steps.is_empty() {
        panel.wait -= dt;
        if panel.wait <= 0.0 {
            todo = panel.steps.pop_front();
            panel.wait = STEP_SECONDS;
        }
    }
    if *open == OpenPanel::Weapon {
        let rows = rows(&items, &defs, panel.weapon);
        let press = presses(&mut panel, actions.panel_axis.y, dt);
        if press != 0 {
            panel.row = (panel.row as i32 - press).rem_euclid(rows.len() as i32) as usize;
        }
        panel.row = panel.row.min(rows.len() - 1);
        if actions.panel_accept {
            // A press stops a run that is going.
            panel.steps.clear();
            todo = Some(rows[panel.row]);
        }
    }
    let Some(row) = todo else {
        return;
    };
    let done = match row {
        Row::Move(id, state, value) => {
            fitting::set_state(&mut items, &defs, ground, **holder, id, state, value)
        }
        Row::Cycle(id, index) => cycle(&mut items, &defs, id, index, &mut told.0, &mut told.1),
        Row::All => {
            if let Some(weapon) = panel.weapon {
                panel.steps = all_steps(&items, &defs, weapon);
                panel.wait = 0.0;
            }
            Ok(())
        }
        Row::Contacts => {
            panel.contacts = !panel.contacts;
            Ok(())
        }
    };
    let what = describe(&items, &defs, row, false);
    panel.said = match done {
        Ok(()) => what,
        Err(reject) => format!("{what}: {}", reject.text()),
    };
}

/// A row in words; `before` as something to do, else as something done.
fn describe(items: &Items, defs: &Definitions, row: Row, before: bool) -> String {
    let def_of = |id: ItemId| items.get(id).map(|item| defs.get(item.def));
    match row {
        Row::Move(id, state, value) => def_of(id)
            .and_then(|def| {
                let state = def.states().get(usize::from(state))?;
                let value = state.values.get(usize::from(value))?;
                Some(format!("{:<16} {} -> {value}", def.label, state.label))
            })
            .unwrap_or_default(),
        Row::Cycle(id, cycle) => def_of(id)
            .and_then(|def| {
                let cycle = def.cycles().get(usize::from(cycle))?;
                Some(format!("{:<16} {}", def.label, cycle.label))
            })
            .unwrap_or_default(),
        Row::All if before => "Cycle all".to_owned(),
        Row::All => "Cycling all".to_owned(),
        Row::Contacts => "Contact points".to_owned(),
    }
}

fn show_panel(
    open: Res<OpenPanel>,
    items: Res<Items>,
    defs: Res<Definitions>,
    state: Res<Panel>,
    panel: Single<&Children, With<WeaponPanel>>,
    mut texts: Query<&mut Text>,
) {
    let changed = state.is_changed() || open.is_changed() || items.is_changed();
    if *open != OpenPanel::Weapon || !changed {
        return;
    }
    let Some(mut text) = panel.first().and_then(|child| texts.get_mut(*child).ok()) else {
        return;
    };
    let mut out = String::from("Weapon (F11)   Up/Down choose   Enter do\n");
    match state.weapon.and_then(|id| items.get(id)) {
        Some(item) => {
            let def = defs.get(item.def);
            let parts = fitting::parts(&items, &defs, item.id).len();
            let (w, h) = fitting::footprint(&items, &defs, item.id);
            let _ = write!(
                out,
                "{}   {parts} parts   {w} x {h} cells   {:.2} kg",
                def.name,
                fitting::weight(&items, &defs, item.id)
            );
            if let Some(mode) = fitting::fire_mode(&items, &defs, item.id) {
                let _ = write!(out, "   {}", mode.label());
            }
            if fitting::incomplete(&items, &defs, item.id) {
                out.push_str("   incomplete");
            }
            out.push('\n');
        }
        None => out.push_str("no weapon in the hands or within reach (F8 spawns one)\n"),
    }
    for (at, row) in rows(&items, &defs, state.weapon).into_iter().enumerate() {
        let mark = if at == state.row { '>' } else { ' ' };
        let _ = write!(out, "{mark} {}", describe(&items, &defs, row, true));
        match row {
            Row::Contacts if state.contacts => out.push_str(": drawn"),
            Row::Contacts => out.push_str(": off"),
            Row::All if !state.steps.is_empty() => {
                let _ = write!(out, ": {} to go", state.steps.len());
            }
            _ => {}
        }
        out.push('\n');
    }
    if !state.said.is_empty() {
        let _ = write!(out, "{}", state.said.trim());
    }
    text.0 = out;
}

/// Draws the contact points of the panel's weapon on its model in the
/// world, each with its name.
fn draw_contacts(
    panel: Res<Panel>,
    items: Res<Items>,
    defs: Res<Definitions>,
    mut gizmos: Gizmos<ContactGizmos>,
    assemblies: Query<(&Assembly, &GlobalTransform)>,
    camera: Single<(&Camera, &GlobalTransform), With<PlayerCamera>>,
    mut labels: Query<(&ContactLabel, &mut Text, &mut Node, &mut Visibility)>,
) {
    let (camera, eye) = *camera;
    // Of the models that show it, the one in the world: the nearest (the
    // studio's stands are far off).
    let shown = panel
        .weapon
        .filter(|_| panel.contacts)
        .filter(|id| items.get(*id).is_some())
        .and_then(|weapon| {
            assemblies
                .iter()
                .filter(|(assembly, _)| assembly.follow == Some(weapon))
                .min_by(|a, b| {
                    let from = |at: &GlobalTransform| at.translation().distance(eye.translation());
                    from(a.1).total_cmp(&from(b.1))
                })
        });
    let points = shown.map_or(Vec::new(), |(assembly, at)| {
        let spec: &Spec = &assembly.spec;
        contacts(spec, &defs)
            .into_iter()
            .map(|reach| (reach.name, reach.hand, at.affine() * reach.at))
            .collect()
    });
    for (_, _, at) in &points {
        let origin = Vec3::from(at.translation);
        for (axis, colour) in [
            (Vec3::X, css::RED),
            (Vec3::Y, css::LIME),
            (Vec3::Z, css::BLUE),
        ] {
            let tip = origin + at.transform_vector3(axis).normalize_or_zero() * AXIS;
            gizmos.line(origin, tip, colour);
        }
    }
    for (label, mut text, mut node, mut visible) in &mut labels {
        let place = points.get(label.0).and_then(|(name, hand, at)| {
            let on_screen = camera
                .world_to_viewport(eye, Vec3::from(at.translation))
                .ok()?;
            Some((format!("{name} ({hand:?})"), on_screen))
        });
        let wanted = match place {
            Some((name, on_screen)) => {
                if text.0 != name {
                    text.0 = name;
                }
                let (left, top) = (px(on_screen.x + 6.0), px(on_screen.y - 14.0));
                if node.left != left || node.top != top {
                    node.left = left;
                    node.top = top;
                }
                Visibility::Visible
            }
            None => Visibility::Hidden,
        };
        if *visible != wanted {
            *visible = wanted;
        }
    }
}
