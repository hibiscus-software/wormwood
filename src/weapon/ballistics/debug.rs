/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The firing part of the Weapon tab (handoff W4): the trigger, the
//! charging handle and the bolt catch of the weapon in the hands as
//! buttons, the flight of the last shots drawn in the world for ten
//! seconds, what became of each of the last twenty, and numbered marks
//! downrange to shoot at.

use std::fmt::Write;

use bevy::{color::palettes::css, prelude::*};
use bevy_mod_imgui::ImguiContext;
use imgui::{TreeNodeFlags, Ui};

use super::{
    terminal::Outcome,
    world::{Bullets, Trail, Trails},
};
use crate::{
    debug::panel::{self, PanelSystems},
    input::OpenPanel,
    inventory::{
        Definitions, Items, fitting,
        instance::{Chamber, Holder, ItemId, Known},
    },
    player::{Player, PlayerCamera},
    weapon::{
        action::{Bolt, Hammer},
        debug::TabDrawn,
        faults::ChamberLooked,
        fire::{self, Ask, Triggers, WorkAction},
    },
};

/// Seconds the flight of a shot stays drawn.
const DRAWN_SECONDS: f32 = 10.0;
/// Where the marks stand, metres from where they were set.
const MARKS: [f32; 5] = [25.0, 50.0, 100.0, 200.0, 300.0];
/// Seconds the trigger is held for "fire one" and for "fire burst".
const TAP: f32 = 0.03;
const BURST: f32 = 0.45;

#[derive(Default, Reflect, GizmoConfigGroup)]
struct RangeGizmos;

/// The number of one mark, kept over it on the screen.
#[derive(Component)]
struct MarkLabel(usize);

#[derive(Resource)]
struct Range {
    /// The flights of the last shots are drawn.
    paths: bool,
    /// The marks: where they were set from, and the way they run.
    marks: Option<(Vec3, Vec3)>,
    /// The trigger the tab holds, and the seconds until it lets go.
    pull: Option<(ItemId, f32)>,
}

impl Default for Range {
    fn default() -> Self {
        Self {
            paths: true,
            marks: None,
            pull: None,
        }
    }
}

/// One thing the buttons ask for.
#[derive(Clone, Copy, PartialEq)]
enum Click {
    Work(Ask, f32),
    /// Look into the magazine and the chamber (until a take does it).
    Check,
    Paths(bool),
    Marks(bool),
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Range>()
        .init_gizmo_group::<RangeGizmos>()
        .add_systems(Startup, (spawn_labels, set_up_gizmos))
        .add_systems(
            Update,
            (draw, let_go, draw_range)
                .chain()
                .in_set(PanelSystems::Tabs)
                .after(TabDrawn),
        );
}

fn set_up_gizmos(mut store: ResMut<GizmoConfigStore>) {
    let config = store.config_mut::<RangeGizmos>().0;
    config.line.width = 1.5;
}

fn spawn_labels(mut commands: Commands) {
    for index in 0..MARKS.len() {
        commands.spawn((
            Name::new("Range mark label"),
            MarkLabel(index),
            Text::default(),
            TextFont {
                font_size: FontSize::Px(13.0),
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

/// What became of a shot, in a line.
fn line(defs: &Definitions, trail: &Trail) -> String {
    let load = defs
        .get(trail.load)
        .ammo
        .as_ref()
        .map_or("?", |ammo| ammo.load.as_str());
    let mut line = format!("#{} {load} {:.0} m/s", trail.id, trail.speed);
    for hit in &trail.hits {
        let what = match hit.outcome {
            Outcome::Stopped => "stopped".to_owned(),
            Outcome::Through { speed, .. } => format!("through, {speed:.0} m/s left"),
            Outcome::Glanced { speed, .. } => format!("glanced, {speed:.0} m/s left"),
        };
        let _ = write!(
            line,
            "  >  {} at {:.1} m, {:.0} m/s, {:.0} J: {what}",
            hit.material.label(),
            hit.travelled,
            hit.speed,
            hit.energy
        );
    }
    match trail.ended {
        Some((seconds, metres))
            if trail
                .hits
                .last()
                .is_none_or(|hit| hit.outcome != Outcome::Stopped) =>
        {
            let _ = write!(line, "  >  spent after {metres:.0} m, {seconds:.2} s");
        }
        Some((seconds, _)) => {
            let _ = write!(line, "  ({seconds:.3} s)");
        }
        None => line.push_str("  ..."),
    }
    line
}

/// The widgets, and what was clicked among them.
#[allow(clippy::too_many_arguments)]
fn widgets(
    ui: &Ui,
    items: &Items,
    defs: &Definitions,
    triggers: &Triggers,
    range: &Range,
    weapon: Option<ItemId>,
    flying: usize,
    trails: &Trails,
) -> Option<Click> {
    let mut clicked = None;
    if !ui.collapsing_header("Firing", TreeNodeFlags::DEFAULT_OPEN) {
        return None;
    }
    let action = weapon.and_then(|weapon| fire::read(items, defs, triggers, weapon));
    match (weapon, action) {
        (Some(weapon), Some(action)) => {
            let load = |load| {
                defs.get(load)
                    .ammo
                    .as_ref()
                    .map_or("?", |ammo| ammo.load.as_str())
            };
            let chamber = match action.chamber {
                Chamber::Empty => "empty".to_owned(),
                Chamber::Live(round) => load(round).to_owned(),
                Chamber::Spent(round) => format!("{} case", load(round)),
            };
            let magazine = fire::magazine(items, defs, weapon)
                .and_then(|magazine| items.get(magazine))
                .map_or("none".to_owned(), |magazine| {
                    let top = magazine.rounds.last().map_or("", |round| load(*round));
                    format!("{} {top}", magazine.rounds.len())
                });
            ui.text(format!(
                "{}   chamber {chamber}   bolt {}   hammer {}   magazine {magazine}",
                action.mode.label(),
                match action.bolt {
                    Bolt::Forward => "forward",
                    Bolt::Back => "back",
                    Bolt::Locked => "locked back",
                },
                match action.hammer {
                    Hammer::Cocked => "cocked",
                    Hammer::Down => "down",
                },
            ));
            let figures = fitting::figures(items, defs, weapon);
            ui.text(format!(
                "speed x{:.3}   weapon {} MOA   zero {:.0} m{}",
                figures.velocity_factor,
                figures
                    .accuracy_moa
                    .map_or("-".to_owned(), |moa| format!("{moa:.1}")),
                figures.zero_m,
                if figures.suppressed {
                    "   suppressed"
                } else {
                    ""
                },
            ));
        }
        _ => ui.text_disabled("no weapon up in the hands (2 or 3 takes one up)"),
    }
    ui.disabled(action.is_none(), || {
        for (name, ask, held) in [
            ("Fire one", Ask::Press, TAP),
            ("Fire burst", Ask::Press, BURST),
            ("Charge", Ask::Charge, 0.0),
            ("Bolt release", Ask::BoltRelease, 0.0),
        ] {
            if ui.button(name) {
                clicked = Some(Click::Work(ask, held));
            }
            ui.same_line();
        }
    });
    ui.disabled(action.is_none(), || {
        if ui.button("Check magazine and chamber") {
            clicked = Some(Click::Check);
        }
    });
    let mut paths = range.paths;
    if ui.checkbox("Flight paths", &mut paths) {
        clicked = Some(Click::Paths(paths));
    }
    ui.same_line();
    let mut marks = range.marks.is_some();
    if ui.checkbox("Marks at 25, 50, 100, 200, 300 m", &mut marks) {
        clicked = Some(Click::Marks(marks));
    }
    ui.text(format!("{flying} in the air"));
    for trail in trails.0.iter().rev() {
        ui.text_wrapped(line(defs, trail));
    }
    clicked
}

#[allow(clippy::too_many_arguments)]
fn draw(
    mut context: NonSendMut<ImguiContext>,
    open: Res<OpenPanel>,
    (mut items, defs, triggers): (ResMut<Items>, Res<Definitions>, Res<Triggers>),
    (bullets, trails): (Res<Bullets>, Res<Trails>),
    (mut range, mut work, mut looked): (
        ResMut<Range>,
        MessageWriter<WorkAction>,
        MessageWriter<ChamberLooked>,
    ),
    mut checks: Local<Vec<ItemId>>,
    holder: Single<&Holder, With<Player>>,
    camera: Query<&GlobalTransform, With<PlayerCamera>>,
) {
    let weapon = items.raised(**holder).map(|(weapon, _)| weapon);
    // What was asked to be looked into last frame.
    for weapon in checks.drain(..) {
        // Whoever looks sees what has stopped it too.
        looked.write(ChamberLooked { weapon });
        let count = fire::magazine(&items, &defs, weapon)
            .and_then(|magazine| Some((magazine, items.get(magazine)?.rounds.len() as u16)));
        if let Some((magazine, rounds)) = count {
            items.set_known(magazine, Known::Counted { rounds, since: 0 });
        }
        items.set_known(
            weapon,
            Known::Counted {
                rounds: 0,
                since: 0,
            },
        );
    }
    let mut clicked = None;
    panel::tab(&mut context, &open, OpenPanel::Weapon, |ui| {
        clicked = widgets(
            ui,
            &items,
            &defs,
            &triggers,
            &range,
            weapon,
            bullets.len(),
            &trails,
        );
    });
    match (clicked, weapon) {
        (Some(Click::Work(ask, held)), Some(weapon)) => {
            work.write(WorkAction { weapon, ask });
            if ask == Ask::Press {
                range.pull = Some((weapon, held));
            }
        }
        (Some(Click::Check), Some(weapon)) => checks.push(weapon),
        (Some(Click::Paths(on)), _) => range.paths = on,
        (Some(Click::Marks(on)), _) => {
            // From the eye, the way it looks, level.
            range.marks = camera.iter().next().filter(|_| on).and_then(|eye| {
                let level = eye.forward().as_vec3().with_y(0.0).try_normalize()?;
                Some((eye.translation(), level))
            });
        }
        _ => {}
    }
}

/// Lets go of the trigger the tab pulled, when its time is up.
fn let_go(time: Res<Time>, mut range: ResMut<Range>, mut work: MessageWriter<WorkAction>) {
    let Some((weapon, left)) = range.pull else {
        return;
    };
    let left = left - time.delta_secs();
    if left <= 0.0 {
        work.write(WorkAction {
            weapon,
            ask: Ask::Release,
        });
        range.pull = None;
    } else {
        range.pull = Some((weapon, left));
    }
}

/// Draws the flights of the last shots and the marks, in the world.
fn draw_range(
    time: Res<Time<Fixed>>,
    range: Res<Range>,
    trails: Res<Trails>,
    mut gizmos: Gizmos<RangeGizmos>,
    camera: Single<(&Camera, &GlobalTransform), With<PlayerCamera>>,
    mut labels: Query<(&MarkLabel, &mut Text, &mut Node, &mut Visibility)>,
) {
    let (camera, eye) = *camera;
    if range.paths {
        let now = time.elapsed_secs();
        for trail in &trails.0 {
            if now - trail.fired > DRAWN_SECONDS {
                continue;
            }
            gizmos.linestrip(trail.points.iter().copied(), css::YELLOW);
            for hit in &trail.hits {
                let colour = match hit.outcome {
                    Outcome::Stopped => css::RED,
                    Outcome::Through { .. } => css::ORANGE,
                    Outcome::Glanced { .. } => css::AQUA,
                };
                for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                    gizmos.line(hit.point - axis * 0.06, hit.point + axis * 0.06, colour);
                }
                gizmos.line(hit.point, hit.point + hit.normal * 0.15, colour);
            }
        }
    }
    let marks: Vec<(f32, Vec3)> = range.marks.map_or(Vec::new(), |(from, way)| {
        MARKS
            .iter()
            .map(|metres| (*metres, from + way * *metres))
            .collect()
    });
    for (metres, at) in &marks {
        // A ring a hand across for every 25 m, so that each looks much
        // the same size, with a cross through its middle.
        let size = 0.1 * metres / 25.0;
        let facing = range.marks.map_or(Vec3::Z, |(_, way)| -way);
        let turned = Quat::from_rotation_arc(Vec3::Z, facing);
        gizmos.circle(Isometry3d::new(*at, turned), size, css::WHITE);
        let side = turned * Vec3::X;
        gizmos.line(*at - side * size, *at + side * size, css::WHITE);
        gizmos.line(*at - Vec3::Y * size, *at + Vec3::Y * size, css::WHITE);
    }
    for (label, mut text, mut node, mut visible) in &mut labels {
        let place = marks.get(label.0).and_then(|(metres, at)| {
            let on_screen = camera.world_to_viewport(eye, *at).ok()?;
            Some((format!("{}  {metres:.0} m", label.0 + 1), on_screen))
        });
        let wanted = match place {
            Some((name, on_screen)) => {
                if text.0 != name {
                    text.0 = name;
                }
                let (left, top) = (px(on_screen.x + 8.0), px(on_screen.y - 18.0));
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
