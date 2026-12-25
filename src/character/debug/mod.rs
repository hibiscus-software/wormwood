/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The character panel (`F5`): the character marked [`Inspected`] (the
//! player's body), what was measured from it, and controls to change it.
//!
//! Up and Down pick a row; Left and Right change it (held, they repeat);
//! Delete puts a colour row back to what `characters.ron` gives. The rows:
//! which character it is, what it wears (everything, everything but one
//! garment in turn, nothing), the level of detail (by
//! distance or held), whether its head is drawn for the camera inside it,
//! the skeleton drawn over it, the skin tint and the eye colour.
//!
//! Then the rifle review ([`rifle`]): the rifle takes and the finger
//! poses, played, stopped and stepped on the character, with Enter to
//! play a handling take again.
//!
//! Below those, how the character is moving: what its owner says of it
//! ([`OwnerNotes`]: stance, posture, capsule, clearance, speed) and what
//! its animation is playing (the groups and clips with their weights).
//!
//! Nothing here knows whose body it is. Changing the character changes
//! [`Character`] on the inspected entity and whoever owns it follows; the
//! head row only sets [`DrawHead`], which the owner of the camera reads.

pub mod rifle;
mod upper;

use std::fmt::Write;

use bevy::prelude::*;

use rifle::RifleRow;
pub use rifle::{ReviewCamera, RifleReview};
use upper::{UpperGizmos, UpperReview, UpperRow};

use super::{
    animation::{
        AnimationReport,
        rifle::{Grips, HandPoses, RifleDrive, RifleLayer, RifleMotion},
    },
    ik::{
        Footing,
        hands::{HandNote, HandsReached},
    },
    materials::CharacterColours,
    model::{Character, CharacterLibrary, CharacterLod},
    procedural::{PoseTuning, Posed, UpperBody},
    skeleton::{BodyMeasurements, Bone, CharacterSkeleton},
    wearables::{Bald, Wearing},
};
use crate::input::{Actions, OpenPanel};

/// Held arrows repeat after this delay, at this interval (seconds).
const REPEAT_DELAY: f32 = 0.35;
const REPEAT_INTERVAL: f32 = 0.05;
/// One press on a colour row.
const TINT_STEP: f32 = 0.02;
const IRIS_STEP: f32 = 0.05;
/// The most a colour factor can be set to.
const TINT_MAX: f32 = 2.0;
const IRIS_MAX: f32 = 4.0;
/// Where the panel starts, pixels from the top of the window.
const PANEL_TOP: f32 = 232.0;
/// Half the length of the cross drawn at a socket, metres.
const SOCKET_MARK: f32 = 0.02;

/// The character the panel shows and steers.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Inspected;

/// Lines the owner of a character writes for the panel: a label and what
/// to say of it. The panel knows nothing about who moves a character.
#[derive(Component, Clone, Debug, Default)]
pub struct OwnerNotes {
    pub lines: Vec<(&'static str, String)>,
}

/// How many clips the panel lists, heaviest first.
const CLIPS_SHOWN: usize = 6;

/// Draw the head of the inspected character even for the camera that
/// looks out of it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrawHead(pub bool);

/// The lines of the skeleton view; drawn over the body, off until asked
/// for.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct SkeletonGizmos;

#[derive(Component, Debug)]
struct CharacterPanel;

/// A row of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Character,
    Garment,
    Hair,
    Level,
    Head,
    Skeleton,
    /// A channel of the skin tint.
    Skin(usize),
    /// A channel of the eye colour.
    Iris(usize),
    /// A row of the rifle review.
    Rifle(RifleRow),
    /// A row of the upper body's layers and solvers.
    Upper(UpperRow),
}

const ROWS: [Row; 29] = [
    Row::Character,
    Row::Garment,
    Row::Hair,
    Row::Level,
    Row::Head,
    Row::Skeleton,
    Row::Skin(0),
    Row::Skin(1),
    Row::Skin(2),
    Row::Iris(0),
    Row::Iris(1),
    Row::Iris(2),
    Row::Rifle(RifleRow::Take),
    Row::Rifle(RifleRow::Playing),
    Row::Rifle(RifleRow::Step),
    Row::Rifle(RifleRow::Loop),
    Row::Rifle(RifleRow::Speed),
    Row::Rifle(RifleRow::Pose),
    Row::Rifle(RifleRow::Camera),
    Row::Upper(UpperRow::Lean),
    Row::Upper(UpperRow::Aim),
    Row::Upper(UpperRow::Breathing),
    Row::Upper(UpperRow::Feet),
    Row::Upper(UpperRow::Hands),
    Row::Upper(UpperRow::Lines),
    Row::Upper(UpperRow::Target),
    Row::Upper(UpperRow::TargetAt(0)),
    Row::Upper(UpperRow::TargetAt(1)),
    Row::Upper(UpperRow::TargetAt(2)),
];

const CHANNELS: [&str; 3] = ["red", "green", "blue"];

/// Which row is picked and the arrow repeat.
#[derive(Resource, Debug, Default)]
struct PanelCursor {
    row: usize,
    held: IVec2,
    held_for: f32,
    repeat: f32,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<PanelCursor>()
        .init_resource::<DrawHead>()
        .init_gizmo_group::<SkeletonGizmos>()
        .add_systems(Startup, (spawn_panel, set_up_gizmos))
        .add_systems(
            Update,
            (toggle_panel, steer, show_panel, draw_skeleton).chain(),
        );
    rifle::build(app);
    upper::build(app);
}

fn set_up_gizmos(mut store: ResMut<GizmoConfigStore>) {
    let config = store.config_mut::<SkeletonGizmos>().0;
    config.enabled = false;
    // In front of the body it is inside of.
    config.depth_bias = -1.0;
    config.line.width = 2.0;
}

fn spawn_panel(mut commands: Commands) {
    commands
        .spawn((
            Name::new("Character panel"),
            Node {
                position_type: PositionType::Absolute,
                // Under the minimap.
                top: px(PANEL_TOP),
                right: px(8.0),
                padding: px(6.0).all(),
                border_radius: BorderRadius::all(px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            Visibility::Hidden,
            CharacterPanel,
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
    mut panel: Single<&mut Visibility, With<CharacterPanel>>,
) {
    if actions.toggle_character_panel {
        *open = match *open {
            OpenPanel::Character => OpenPanel::None,
            _ => OpenPanel::Character,
        };
    }
    let wanted = match *open {
        OpenPanel::Character => Visibility::Visible,
        _ => Visibility::Hidden,
    };
    if **panel != wanted {
        **panel = wanted;
    }
}

/// Arrow presses this frame, with held keys repeating.
fn presses(cursor: &mut PanelCursor, axis: IVec2, dt: f32) -> IVec2 {
    if axis != cursor.held {
        cursor.held = axis;
        cursor.held_for = 0.0;
        cursor.repeat = 0.0;
        return axis;
    }
    if axis == IVec2::ZERO {
        return IVec2::ZERO;
    }
    cursor.held_for += dt;
    if cursor.held_for < REPEAT_DELAY {
        return IVec2::ZERO;
    }
    cursor.repeat += dt;
    if cursor.repeat >= REPEAT_INTERVAL {
        cursor.repeat = 0.0;
        return axis;
    }
    IVec2::ZERO
}

/// What the panel changes on the inspected character.
type Steered<'a> = (
    Entity,
    &'a mut Character,
    Option<&'a mut Wearing>,
    Has<Bald>,
    Option<&'a CharacterLod>,
    Option<&'a mut CharacterColours>,
    Option<&'a mut RifleDrive>,
    Option<&'a mut UpperBody>,
);

/// What the garment row steps through: everything the character's entry
/// gives it, that without each garment in turn, and nothing.
fn outfits(library: &CharacterLibrary, id: &str) -> Vec<Wearing> {
    let all = Wearing::all(library, id);
    let mut choices = vec![all.clone()];
    if all.0.len() > 1 {
        for key in &all.0 {
            let mut without = all.clone();
            without.0.remove(key);
            choices.push(without);
        }
    }
    if !all.0.is_empty() {
        choices.push(Wearing::default());
    }
    choices
}

/// The level after this one: by distance, then each level held.
fn next_level(lod: CharacterLod, step: i32) -> CharacterLod {
    let index = match lod {
        CharacterLod::Auto => 0,
        CharacterLod::Fixed(level) => i32::from(level) + 1,
    };
    match (index + step).rem_euclid(4) {
        0 => CharacterLod::Auto,
        held => CharacterLod::Fixed(held as u8 - 1),
    }
}

#[allow(clippy::too_many_arguments)]
fn steer(
    mut commands: Commands,
    time: Res<Time<Real>>,
    actions: Res<Actions>,
    open: Res<OpenPanel>,
    library: Res<CharacterLibrary>,
    (motion, poses): (Res<RifleMotion>, Res<HandPoses>),
    mut cursor: ResMut<PanelCursor>,
    mut draw_head: ResMut<DrawHead>,
    (mut review, mut upper_review): (ResMut<RifleReview>, ResMut<UpperReview>),
    mut gizmos: ResMut<GizmoConfigStore>,
    mut inspected: Query<Steered, With<Inspected>>,
) {
    if *open != OpenPanel::Character {
        return;
    }
    let press = presses(&mut cursor, actions.panel_axis, time.delta_secs());
    if press.y != 0 {
        cursor.row = (cursor.row as i32 - press.y).rem_euclid(ROWS.len() as i32) as usize;
    }
    let Some((entity, mut character, wearing, bald, lod, colours, mut rifle, upper)) =
        inspected.iter_mut().next()
    else {
        return;
    };
    let row = ROWS[cursor.row];
    if actions.panel_accept
        && let Some(rifle) = &mut rifle
    {
        rifle::replay(&review, rifle);
    }
    if actions.panel_clear {
        if let (Some(mut colours), Some(entry)) = (colours, library.characters.get(&character.id)) {
            match row {
                Row::Skin(channel) => colours.skin_tint[channel] = entry.skin_tint[channel],
                Row::Iris(channel) => {
                    let eyes = entry.eyes;
                    colours.iris_inner[channel] = eyes.map_or(1.0, |eyes| eyes.iris_inner[channel]);
                    colours.iris_outer[channel] = eyes.map_or(1.0, |eyes| eyes.iris_outer[channel]);
                }
                _ => {}
            }
        }
        return;
    }
    if press.x == 0 {
        return;
    }
    match row {
        Row::Character => {
            let ids: Vec<&String> = library.characters.keys().collect();
            let now = ids.iter().position(|id| **id == character.id).unwrap_or(0);
            let next = (now as i32 + press.x).rem_euclid(ids.len() as i32) as usize;
            if *ids[next] != character.id {
                character.id.clone_from(ids[next]);
            }
        }
        Row::Garment => {
            if let Some(mut wearing) = wearing {
                let choices = outfits(&library, &character.id);
                let now = choices.iter().position(|choice| *choice == *wearing);
                let next = (now.unwrap_or(0) as i32 + press.x).rem_euclid(choices.len() as i32);
                *wearing = choices[next as usize].clone();
            }
        }
        Row::Hair => {
            if bald {
                commands.entity(entity).remove::<Bald>();
            } else {
                commands.entity(entity).insert(Bald);
            }
        }
        Row::Level => {
            let next = next_level(lod.copied().unwrap_or_default(), press.x);
            commands.entity(entity).insert(next);
        }
        Row::Head => draw_head.0 = !draw_head.0,
        Row::Skeleton => {
            let config = gizmos.config_mut::<SkeletonGizmos>().0;
            config.enabled = !config.enabled;
        }
        Row::Skin(channel) => {
            if let Some(mut colours) = colours {
                let next = colours.skin_tint[channel] + TINT_STEP * press.x as f32;
                colours.skin_tint[channel] = next.clamp(0.0, TINT_MAX);
            }
        }
        Row::Iris(channel) => {
            if let Some(mut colours) = colours {
                // Both ends of the iris move together and keep their
                // difference.
                let step = IRIS_STEP * press.x as f32;
                let inner = (colours.iris_inner[channel] + step).clamp(0.0, IRIS_MAX);
                let outer = (colours.iris_outer[channel] + step).clamp(0.0, IRIS_MAX);
                colours.iris_inner[channel] = inner;
                colours.iris_outer[channel] = outer;
            }
        }
        Row::Rifle(row) => {
            if let Some(mut rifle) = rifle {
                rifle::steer(&mut review, &mut rifle, &motion, &poses, row, press.x);
            }
        }
        Row::Upper(row) => upper::steer(&mut upper_review, upper, &mut gizmos, row, press.x),
    }
}

/// What the panel shows of the inspected character.
type Shown<'a> = (
    &'a Character,
    Option<&'a Wearing>,
    Has<Bald>,
    Option<&'a CharacterLod>,
    Option<&'a CharacterColours>,
    Option<&'a BodyMeasurements>,
    Option<&'a CharacterSkeleton>,
    Option<&'a OwnerNotes>,
    Option<&'a AnimationReport>,
    Option<&'a RifleLayer>,
    (
        Option<&'a UpperBody>,
        Option<&'a Posed>,
        Option<&'a Footing>,
    ),
    (Option<&'a HandsReached>, Option<&'a HandNote>),
);

fn show_panel(
    panel: Single<(&Visibility, &Children), With<CharacterPanel>>,
    (cursor, draw_head): (Res<PanelCursor>, Res<DrawHead>),
    gizmos: Res<GizmoConfigStore>,
    (upper_review, tuning): (Res<UpperReview>, Option<Res<PoseTuning>>),
    (review, motion, poses, grips): (
        Res<RifleReview>,
        Res<RifleMotion>,
        Res<HandPoses>,
        Res<Grips>,
    ),
    inspected: Query<Shown, With<Inspected>>,
    mut texts: Query<&mut Text>,
) {
    let (visibility, children) = *panel;
    if *visibility == Visibility::Hidden {
        return;
    }
    let Some(mut text) = children
        .first()
        .and_then(|&child| texts.get_mut(child).ok())
    else {
        return;
    };
    let mut out = String::from("Character (F5)\n");
    let Some((
        character,
        wearing,
        bald,
        lod,
        colours,
        measurements,
        skeleton,
        notes,
        report,
        layer,
        (upper, posed, footing),
        hands,
    )) = inspected.iter().next()
    else {
        out.push_str("no character to look at");
        if **text != out {
            **text = out;
        }
        return;
    };
    for (index, row) in ROWS.iter().enumerate() {
        let mark = if index == cursor.row { '>' } else { ' ' };
        let (label, value) = match *row {
            Row::Character => ("character".to_owned(), character.id.clone()),
            Row::Garment => (
                "garment".to_owned(),
                match wearing {
                    Some(wearing) if wearing.0.is_empty() => "off".to_owned(),
                    Some(wearing) => wearing.0.iter().cloned().collect::<Vec<_>>().join(", "),
                    None => "none".to_owned(),
                },
            ),
            Row::Hair => (
                "hair".to_owned(),
                if bald { "bald" } else { "on" }.to_owned(),
            ),
            Row::Level => (
                "level of detail".to_owned(),
                match lod.copied().unwrap_or_default() {
                    CharacterLod::Auto => "by distance".to_owned(),
                    CharacterLod::Fixed(level) => format!("{level} held"),
                },
            ),
            Row::Head => (
                "own head".to_owned(),
                if draw_head.0 {
                    "always drawn"
                } else {
                    "hidden from its own camera"
                }
                .to_owned(),
            ),
            Row::Skeleton => (
                "skeleton".to_owned(),
                if gizmos.config::<SkeletonGizmos>().0.enabled {
                    "drawn"
                } else {
                    "off"
                }
                .to_owned(),
            ),
            Row::Skin(channel) => (
                format!("skin tint {}", CHANNELS[channel]),
                colours.map_or_else(
                    || "-".to_owned(),
                    |colours| format!("{:.2}", colours.skin_tint[channel]),
                ),
            ),
            Row::Iris(channel) => (
                format!("eye colour {}", CHANNELS[channel]),
                colours.map_or_else(
                    || "-".to_owned(),
                    |colours| {
                        format!(
                            "{:.2} to {:.2}",
                            colours.iris_inner[channel], colours.iris_outer[channel]
                        )
                    },
                ),
            ),
            Row::Rifle(row) => {
                let (label, value) = rifle::row(&review, &motion, &poses, row);
                (label.to_owned(), value)
            }
            Row::Upper(row) => {
                let lines = gizmos.config::<UpperGizmos>().0.enabled;
                let (label, value) = upper::row(&upper_review, upper, lines, row);
                (label.to_owned(), value)
            }
        };
        let _ = writeln!(out, "{mark} {label:<18} {value}");
    }
    out.push('\n');
    // The review needs the room the body's measurements take.
    match measurements.filter(|_| !review.on()) {
        Some(body) => {
            let _ = writeln!(out, "height             {:.3} m", body.height);
            let _ = writeln!(
                out,
                "eyes               {:.3} m up, {:.3} m forward",
                body.eye.y, body.eye.z
            );
            let _ = writeln!(
                out,
                "neck pivot         {:.3} m up, {:.3} m forward",
                body.neck_pivot.y, body.neck_pivot.z
            );
            let _ = writeln!(out, "shoulder joints    {:.3} m apart", body.shoulder_width);
            let _ = writeln!(out, "hip height         {:.3} m", body.hip_height);
            let _ = writeln!(out, "knee height        {:.3} m", body.knee_height);
        }
        None if review.on() => {}
        None => out.push_str("not measured yet\n"),
    }
    if let Some(skeleton) = skeleton.filter(|_| !review.on()) {
        let sockets = skeleton.iter().filter(|(bone, _)| bone.is_socket()).count();
        let _ = writeln!(
            out,
            "skeleton           {} joints, {sockets} sockets",
            skeleton.iter().count() - sockets
        );
    }
    if let Some(notes) = notes.filter(|notes| !notes.lines.is_empty()) {
        out.push('\n');
        for (label, value) in &notes.lines {
            let _ = writeln!(out, "{label:<18} {value}");
        }
    }
    if let Some(report) = report {
        let [upright, prone, changing, air, seated] = report.groups;
        let _ = writeln!(
            out,
            "\nanimation          upright {upright:.2}, prone {prone:.2}, changing {changing:.2}, air {air:.2}, seated {seated:.2}"
        );
        let _ = writeln!(out, "stride             {:.2}", report.stride);
        for (clip, weight) in report.weights.iter().take(CLIPS_SHOWN) {
            let _ = writeln!(out, "  {clip:<16} {weight:.2}");
        }
        if report.weights.len() > CLIPS_SHOWN {
            let _ = writeln!(out, "  and {} more", report.weights.len() - CLIPS_SHOWN);
        }
    }
    if let Some(layer) = layer {
        rifle::describe(&mut out, &review, layer, &motion, &grips);
    }
    if !review.on() {
        upper::describe(&mut out, tuning.as_deref(), (upper, posed), footing, hands);
    }
    if **text != out {
        **text = out;
    }
}

/// Every joint joined to its parent, and a cross at every socket.
fn draw_skeleton(
    mut gizmos: Gizmos<SkeletonGizmos>,
    inspected: Query<&CharacterSkeleton, With<Inspected>>,
    places: Query<&GlobalTransform>,
) {
    let joint = Color::srgb(1.0, 0.85, 0.2);
    let socket = Color::srgb(0.2, 0.9, 1.0);
    for skeleton in &inspected {
        let at = |bone: Bone| {
            skeleton
                .get(bone)
                .and_then(|entity| places.get(entity).ok())
        };
        for (bone, _) in skeleton.iter() {
            let Some(here) = at(bone) else {
                continue;
            };
            if bone.is_socket() {
                for axis in [here.right(), here.up(), here.forward()] {
                    let reach = axis * SOCKET_MARK;
                    gizmos.line(
                        here.translation() - reach,
                        here.translation() + reach,
                        socket,
                    );
                }
            } else if let Some(parent) = bone.parent().and_then(at) {
                gizmos.line(parent.translation(), here.translation(), joint);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_go_round() {
        let mut lod = CharacterLod::Auto;
        let mut seen = Vec::new();
        for _ in 0..4 {
            lod = next_level(lod, 1);
            seen.push(lod);
        }
        assert_eq!(
            seen,
            [
                CharacterLod::Fixed(0),
                CharacterLod::Fixed(1),
                CharacterLod::Fixed(2),
                CharacterLod::Auto
            ]
        );
        assert_eq!(next_level(CharacterLod::Auto, -1), CharacterLod::Fixed(2));
    }
}
