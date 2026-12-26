/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Weapon tab of the debug panel (`debug::panel`): everything that
//! moves on the weapon in the player's hands, or the nearest one within
//! reach. Each state of each part has a button for every value it can
//! have, and each cycle a button that plays it. "Cycle all" runs every
//! state through its values and back and every cycle, one after another;
//! "Draw them" under the contact points draws where the hands go
//! (`inventory::model::contacts`) as small labelled axes: red +X, green
//! +Y (out of the surface), blue +Z (the way the fingers point).
//!
//! This is how the clips are checked until hands and firing exist.
//!
//! `WORMWOOD_WEAPON_PANEL=<1|contacts>` starts the game with the debug
//! panel open (and the contact points drawn), for captures, whose keys
//! are held still.

use std::{collections::VecDeque, fmt::Write};

use bevy::{color::palettes::css, prelude::*};
use bevy_mod_imgui::ImguiContext;
use imgui::{TreeNodeFlags, Ui};

use super::{WeaponPartMoved, WeaponSystems, cycle};
use crate::{
    debug::panel::{self, PanelSystems},
    input::OpenPanel,
    inventory::{
        Definitions, Items, fitting,
        instance::{Holder, ItemId, Location},
        model::{Assembly, PlayCycle, Spec, contacts},
        storage::Ground,
        world::WorldItem,
    },
    player::{Player, PlayerCamera},
};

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

/// The name of one contact point, kept over it on the screen.
#[derive(Component)]
struct ContactLabel(usize);

/// One thing the tab can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// Put a state of an instance to a value.
    Move(ItemId, u8, u8),
    /// Play a cycle of an instance.
    Cycle(ItemId, u8),
    /// Start "cycle all".
    All,
    /// Stop "cycle all" where it is.
    Stop,
    /// Draw the contact points, or not.
    Contacts(bool),
}

const ENV_VAR: &str = "WORMWOOD_WEAPON_PANEL";

#[derive(Resource, Default)]
struct Panel {
    /// The weapon the tab is on.
    weapon: Option<ItemId>,
    /// What the last thing done came to.
    said: String,
    /// "Cycle all": what is still to be done, and the seconds to the
    /// next of it.
    steps: VecDeque<Act>,
    wait: f32,
    contacts: bool,
}

/// The tab's own widgets; what else is drawn in the tab comes after.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TabDrawn;

pub(super) fn build(app: &mut App) {
    app.init_resource::<Panel>()
        .init_gizmo_group::<ContactGizmos>()
        .add_systems(Startup, (spawn_labels, set_up_gizmos, open_as_asked))
        .add_systems(
            Update,
            (choose, draw, draw_contacts)
                .chain()
                .in_set(TabDrawn)
                .in_set(PanelSystems::Tabs)
                .before(WeaponSystems),
        );
}

/// Opens the debug panel as the environment asks.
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

/// The names of the contact points, hidden until there is one to name.
fn spawn_labels(mut commands: Commands) {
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

/// The weapon the tab is on: what the player has in both hands if it is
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
        panel.steps.clear();
    }
}

/// Every state of the weapon through its values and back to rest, and
/// every cycle, with whatever a cycle leaves moved put back after it.
fn all_steps(items: &Items, defs: &Definitions, weapon: ItemId) -> VecDeque<Act> {
    let mut steps = VecDeque::new();
    for part in fitting::parts(items, defs, weapon) {
        let Some(item) = items.get(part) else {
            continue;
        };
        let def = defs.get(item.def);
        for (state, state_def) in def.states().iter().enumerate() {
            for value in 1..state_def.values.len() as u8 {
                steps.push_back(Act::Move(part, state as u8, value));
            }
            steps.push_back(Act::Move(part, state as u8, 0));
        }
        for (cycle, cycle_def) in def.cycles().iter().enumerate() {
            steps.push_back(Act::Cycle(part, cycle as u8));
            for (state, _) in &cycle_def.sets {
                if let Some(state) = def.state(state) {
                    steps.push_back(Act::Move(part, state, 0));
                }
            }
        }
    }
    steps
}

/// The Weapon tab, and "cycle all", which goes on whether or not the tab
/// shows.
#[allow(clippy::too_many_arguments)]
fn draw(
    mut context: NonSendMut<ImguiContext>,
    open: Res<OpenPanel>,
    time: Res<Time<Real>>,
    defs: Res<Definitions>,
    mut panel: ResMut<Panel>,
    mut items: ResMut<Items>,
    mut player: Single<(&Holder, &mut Ground), With<Player>>,
    mut told: (MessageWriter<PlayCycle>, MessageWriter<WeaponPartMoved>),
) {
    let (holder, ground) = &mut *player;
    let mut todo = None;
    if !panel.steps.is_empty() {
        panel.wait -= time.delta_secs();
        if panel.wait <= 0.0 {
            todo = panel.steps.pop_front();
            panel.wait = STEP_SECONDS;
        }
    }
    let mut clicked = None;
    panel::tab(&mut context, &open, OpenPanel::Weapon, |ui| {
        clicked = widgets(ui, &items, &defs, &panel);
    });
    if let Some(act) = clicked {
        // A click stops a run that is going.
        panel.steps.clear();
        todo = Some(act);
    }
    let Some(act) = todo else {
        return;
    };
    let done = match act {
        Act::Move(id, state, value) => {
            fitting::set_state(&mut items, &defs, ground, **holder, id, state, value)
        }
        Act::Cycle(id, index) => cycle(&mut items, &defs, id, index, &mut told.0, &mut told.1),
        Act::All => {
            if let Some(weapon) = panel.weapon {
                panel.steps = all_steps(&items, &defs, weapon);
                panel.wait = 0.0;
            }
            Ok(())
        }
        Act::Stop => Ok(()),
        Act::Contacts(drawn) => {
            panel.contacts = drawn;
            Ok(())
        }
    };
    let what = describe(&items, &defs, act);
    panel.said = match done {
        Ok(()) => what,
        Err(reject) => format!("{what}: {}", reject.text()),
    };
}

/// The widgets of the tab for the weapon as it is now, and what was
/// clicked among them.
fn widgets(ui: &Ui, items: &Items, defs: &Definitions, panel: &Panel) -> Option<Act> {
    let mut clicked = None;
    match panel.weapon.and_then(|id| items.get(id)) {
        Some(item) => {
            let def = defs.get(item.def);
            let parts = fitting::parts(items, defs, item.id).len();
            let (w, h) = fitting::footprint(items, defs, item.id);
            let mut line = format!(
                "{}   {parts} parts   {w} x {h} cells   {:.2} kg",
                def.name,
                fitting::weight(items, defs, item.id)
            );
            if let Some(mode) = fitting::fire_mode(items, defs, item.id) {
                let _ = write!(line, "   {}", mode.label());
            }
            if fitting::incomplete(items, defs, item.id) {
                line.push_str("   incomplete");
            }
            ui.text(line);
        }
        None => ui.text_disabled("no weapon in the hands or within reach (the Items tab has them)"),
    }
    // What the last thing done came to.
    if panel.said.is_empty() {
        ui.text_disabled("nothing done yet");
    } else {
        ui.text_wrapped(format!("Last: {}", panel.said));
    }
    ui.separator();
    if ui.collapsing_header("Moving parts", TreeNodeFlags::DEFAULT_OPEN) {
        ui.disabled(panel.weapon.is_none(), || {
            if ui.button("Cycle all") {
                clicked = Some(Act::All);
            }
        });
        if !panel.steps.is_empty() {
            ui.same_line();
            if ui.button("Stop") {
                clicked = Some(Act::Stop);
            }
            ui.same_line();
            ui.text(format!("{} to go", panel.steps.len()));
        }
        let parts = panel
            .weapon
            .map(|weapon| fitting::parts(items, defs, weapon))
            .unwrap_or_default();
        let mut moving = 0;
        for (at, part) in parts.into_iter().enumerate() {
            let Some(item) = items.get(part) else {
                continue;
            };
            let def = defs.get(item.def);
            if def.states().is_empty() && def.cycles().is_empty() {
                continue;
            }
            moving += 1;
            // Two parts of one kind have the same names.
            let _part = ui.push_id_usize(at);
            ui.separator();
            ui.text(&def.label);
            ui.indent();
            for (state, (state_def, now)) in def.states().iter().zip(&item.states).enumerate() {
                let _state = ui.push_id_usize(state);
                ui.align_text_to_frame_padding();
                ui.text(&state_def.label);
                for (value, name) in state_def.values.iter().enumerate() {
                    let value = value as u8;
                    ui.same_line();
                    if ui.radio_button_bool(name, value == *now) && value != *now {
                        clicked = Some(Act::Move(part, state as u8, value));
                    }
                }
            }
            let _cycles = ui.push_id("cycles");
            for (index, cycle_def) in def.cycles().iter().enumerate() {
                let _cycle = ui.push_id_usize(index);
                if index > 0 {
                    ui.same_line();
                }
                if ui.button(&cycle_def.label) {
                    clicked = Some(Act::Cycle(part, index as u8));
                }
            }
            ui.unindent();
        }
        if panel.weapon.is_some() && moving == 0 {
            ui.text_disabled("nothing on it moves");
        }
    }
    if ui.collapsing_header("Contact points", TreeNodeFlags::DEFAULT_OPEN) {
        let mut drawn = panel.contacts;
        if ui.checkbox("Draw them", &mut drawn) {
            clicked = Some(Act::Contacts(drawn));
        }
        ui.text_disabled("red +X, green +Y (out of the surface), blue +Z (along the fingers)");
    }
    clicked
}

/// What was done, in words.
fn describe(items: &Items, defs: &Definitions, act: Act) -> String {
    let def_of = |id: ItemId| items.get(id).map(|item| defs.get(item.def));
    match act {
        Act::Move(id, state, value) => def_of(id)
            .and_then(|def| {
                let state = def.states().get(usize::from(state))?;
                let value = state.values.get(usize::from(value))?;
                Some(format!("{}: {} -> {value}", def.label, state.label))
            })
            .unwrap_or_default(),
        Act::Cycle(id, cycle) => def_of(id)
            .and_then(|def| {
                let cycle = def.cycles().get(usize::from(cycle))?;
                Some(format!("{}: {}", def.label, cycle.label))
            })
            .unwrap_or_default(),
        Act::All => "Cycling all".to_owned(),
        Act::Stop => "Stopped cycling all".to_owned(),
        Act::Contacts(true) => "Contact points drawn".to_owned(),
        Act::Contacts(false) => "Contact points off".to_owned(),
    }
}

/// Draws the contact points of the tab's weapon on its model in the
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
