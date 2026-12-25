/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The upper body rows of the character panel (handoff 12): each
//! procedural layer and each solver on or off, lines drawn for what the
//! feet and hands are doing, and a hand target that can be moved about
//! to try the arm solver on either body.

use std::fmt::Write as _;

use bevy::prelude::*;

use super::Inspected;
use crate::character::{
    ik::{
        Footing,
        hands::{HandNote, HandTarget, HandTargets, HandsReached},
    },
    procedural::{PoseTuning, Posed, UpperBody},
    skeleton::{BodyMeasurements, Side},
};

/// One press on a row that moves the hand target, metres.
const TARGET_STEP: f32 = 0.02;
/// Half the length of a mark, metres.
const MARK: f32 = 0.04;

/// A row of the upper body's part of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpperRow {
    Lean,
    Aim,
    Breathing,
    Feet,
    Hands,
    Lines,
    Target,
    /// The target along an axis of the character's own space.
    TargetAt(usize),
}

/// The hands the debug target is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TargetFor {
    #[default]
    Off,
    Left,
    Right,
    Both,
}

/// The debug hand target: a grip in the character's own space, relative
/// to the middle of the chest, mirrored for the other hand.
#[derive(Resource, Clone, Copy, Debug)]
pub struct UpperReview {
    target: TargetFor,
    /// From the point between the shoulders: to the hand's own side, up,
    /// forward.
    at: Vec3,
    /// The targets on the character are the review's own.
    wrote: bool,
}

impl Default for UpperReview {
    fn default() -> Self {
        Self {
            target: TargetFor::Off,
            at: Vec3::new(0.18, -0.2, 0.35),
            wrote: false,
        }
    }
}

/// The lines of the upper body view: foot rays and targets, the hips'
/// offset, hand targets.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct UpperGizmos;

pub(super) fn build(app: &mut App) {
    app.init_resource::<UpperReview>()
        .init_gizmo_group::<UpperGizmos>()
        .add_systems(Startup, set_up_gizmos)
        .add_systems(Update, (write_target, draw).chain());
}

fn set_up_gizmos(mut store: ResMut<GizmoConfigStore>) {
    let config = store.config_mut::<UpperGizmos>().0;
    config.enabled = false;
    config.depth_bias = -1.0;
    config.line.width = 2.0;
}

fn on(value: bool) -> String {
    if value { "on" } else { "off" }.to_owned()
}

pub(super) fn row(
    review: &UpperReview,
    upper: Option<&UpperBody>,
    lines: bool,
    row: UpperRow,
) -> (&'static str, String) {
    let layers = upper.map(|upper| upper.layers).unwrap_or_default();
    match row {
        UpperRow::Lean => ("layer: lean", on(layers.lean)),
        UpperRow::Aim => ("layer: aim", on(layers.aim)),
        UpperRow::Breathing => ("layer: breathing", on(layers.breathing)),
        UpperRow::Feet => ("solver: feet", on(layers.feet)),
        UpperRow::Hands => ("solver: hands", on(layers.hands)),
        UpperRow::Lines => (
            "upper body lines",
            if lines { "drawn" } else { "off" }.to_owned(),
        ),
        UpperRow::Target => (
            "hand target",
            match review.target {
                TargetFor::Off => "off",
                TargetFor::Left => "left hand",
                TargetFor::Right => "right hand",
                TargetFor::Both => "both hands",
            }
            .to_owned(),
        ),
        UpperRow::TargetAt(axis) => (
            ["target to the side", "target up", "target forward"][axis],
            format!("{:+.2} m from the chest", review.at[axis]),
        ),
    }
}

pub(super) fn steer(
    review: &mut UpperReview,
    upper: Option<Mut<UpperBody>>,
    store: &mut GizmoConfigStore,
    row: UpperRow,
    step: i32,
) {
    let flip = |upper: Option<Mut<UpperBody>>, pick: fn(&mut UpperBody) -> &mut bool| {
        if let Some(mut upper) = upper {
            let layer = pick(&mut upper);
            *layer = !*layer;
        }
    };
    match row {
        UpperRow::Lean => flip(upper, |upper| &mut upper.layers.lean),
        UpperRow::Aim => flip(upper, |upper| &mut upper.layers.aim),
        UpperRow::Breathing => flip(upper, |upper| &mut upper.layers.breathing),
        UpperRow::Feet => flip(upper, |upper| &mut upper.layers.feet),
        UpperRow::Hands => flip(upper, |upper| &mut upper.layers.hands),
        UpperRow::Lines => {
            let config = store.config_mut::<UpperGizmos>().0;
            config.enabled = !config.enabled;
        }
        UpperRow::Target => {
            const ORDER: [TargetFor; 4] = [
                TargetFor::Off,
                TargetFor::Left,
                TargetFor::Right,
                TargetFor::Both,
            ];
            let now = ORDER
                .iter()
                .position(|of| *of == review.target)
                .unwrap_or(0);
            review.target = ORDER[(now as i32 + step).rem_euclid(4) as usize];
        }
        UpperRow::TargetAt(axis) => {
            review.at[axis] = (review.at[axis] + TARGET_STEP * step as f32).clamp(-1.0, 1.0);
        }
    }
}

/// Gives the inspected character the debug hand target, and takes it
/// away again when it is switched off.
fn write_target(
    mut commands: Commands,
    mut review: ResMut<UpperReview>,
    mut inspected: Query<(Entity, &BodyMeasurements, Option<&mut HandTargets>), With<Inspected>>,
) {
    let Some((entity, body, targets)) = inspected.iter_mut().next() else {
        return;
    };
    if review.target == TargetFor::Off {
        if review.wrote {
            review.wrote = false;
            if let Some(mut targets) = targets {
                *targets = HandTargets::default();
            }
        }
        return;
    }
    let chest = body.neck_pivot;
    let grip = |side: Side, wanted: bool| {
        let sideways = match side {
            Side::Left => review.at.x,
            Side::Right => -review.at.x,
        };
        // Palm down, fingers forward: a quarter turn about the way the
        // body faces from how the wrist joints rest.
        wanted.then(|| HandTarget {
            relative_to: None,
            grip: Transform::from_translation(
                chest + Vec3::new(sideways, review.at.y, review.at.z),
            ),
            weight: 1.0,
            fingers: Vec::new(),
        })
    };
    let wanted = HandTargets {
        left: grip(
            Side::Left,
            matches!(review.target, TargetFor::Left | TargetFor::Both),
        ),
        right: grip(
            Side::Right,
            matches!(review.target, TargetFor::Right | TargetFor::Both),
        ),
    };
    review.wrote = true;
    match targets {
        Some(mut targets) => {
            if *targets != wanted {
                *targets = wanted;
            }
        }
        None => {
            commands.entity(entity).insert(wanted);
        }
    }
}

type Drawn<'a> = (
    &'a GlobalTransform,
    Option<&'a Posed>,
    Option<&'a Footing>,
    Option<&'a HandsReached>,
);

fn draw(mut gizmos: Gizmos<UpperGizmos>, inspected: Query<Drawn, With<Inspected>>) {
    let Some((placed, posed, footing, reached)) = inspected.iter().next() else {
        return;
    };
    let world = |point: Vec3| placed.transform_point(point);
    let cross = |gizmos: &mut Gizmos<UpperGizmos>, at: Vec3, color: Color| {
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            gizmos.line(at - axis * MARK, at + axis * MARK, color);
        }
    };
    let green = Color::srgb(0.2, 1.0, 0.3);
    let amber = Color::srgb(1.0, 0.75, 0.1);
    let red = Color::srgb(1.0, 0.2, 0.2);
    if let (Some(footing), Some(animated)) = (footing, posed.and_then(|posed| posed.animated_feet))
    {
        for (foot, ankle) in footing.feet.iter().zip(animated) {
            // The ray: from where the clips have the ankle to the ground
            // found under it, or a stub where there is none.
            match foot.ground {
                Some(ground) => {
                    let on = world(ankle.with_y(ground.height));
                    gizmos.line(world(ankle), on, green);
                    gizmos.line(on, on + placed.rotation() * ground.normal * 0.15, green);
                }
                None => gizmos.line(world(ankle), world(ankle - Vec3::Y * 0.1), red),
            }
            let color = if foot.short > 0.005 { red } else { amber };
            cross(&mut gizmos, world(foot.target), color);
        }
        // The hips' offset, drawn at the point under the body.
        gizmos.line(world(Vec3::ZERO), world(Vec3::Y * footing.pelvis), amber);
    }
    if let Some(reached) = reached {
        for hand in [reached.left, reached.right].into_iter().flatten() {
            let color = if hand.short > 0.005 { red } else { green };
            cross(&mut gizmos, world(hand.target), color);
        }
    }
}

/// The lines the panel writes under its rows.
pub(super) fn describe(
    out: &mut String,
    tuning: Option<&PoseTuning>,
    (upper, posed): (Option<&UpperBody>, Option<&Posed>),
    footing: Option<&Footing>,
    (reached, note): (Option<&HandsReached>, Option<&HandNote>),
) {
    out.push('\n');
    if let Some(upper) = upper {
        let _ = writeln!(
            out,
            "upper body         lean {:+.1} deg for {:.2} m, look {:+.1} up {:+.1} left, breath {:.0}/min",
            upper.lean.to_degrees(),
            upper.lean_reach,
            upper.pitch.to_degrees(),
            upper.yaw.to_degrees(),
            upper.breath_rate
        );
    }
    if let (Some(tuning), Some(upper)) = (tuning, upper) {
        let pitch = tuning.aim.pitch.at(upper.crouch, upper.lying);
        let spine: f32 = pitch.spine.iter().sum();
        let held: f32 = tuning.aim.held.at(upper.crouch, upper.lying).iter().sum();
        let _ = writeln!(
            out,
            "aim shares         spine {spine:.2}, neck {:.2}, head {:.2} (a rifle: spine {held:.2}, the rest the head's and the arms')",
            pitch.neck, pitch.head
        );
    }
    if let Some(posed) = posed {
        let shift = posed.lean_shift;
        let _ = writeln!(
            out,
            "lean moved eyes    {:+.3} m to its left, {:+.3} up, {:+.3} forward",
            shift.x, shift.y, shift.z
        );
        let shift = posed.settled;
        let _ = writeln!(
            out,
            "eyes settled       {:+.3} m to its left, {:+.3} up, {:+.3} forward",
            shift.x, shift.y, shift.z
        );
        let shift = posed.aim_shift;
        let kept = tuning.map_or(shift, |tuning| tuning.aim.eye.cap(shift));
        let _ = writeln!(
            out,
            "look carried eyes  {:+.3} m to its left, {:+.3} up, {:+.3} forward; the view takes {:+.3}, {:+.3}, {:+.3}",
            shift.x, shift.y, shift.z, kept.x, kept.y, kept.z
        );
    }
    if let Some(footing) = footing {
        let _ = writeln!(
            out,
            "feet               weight {:.2}, hips {:+.3} m",
            footing.weight, footing.pelvis
        );
        for (name, foot) in ["  left", "  right"].into_iter().zip(&footing.feet) {
            let ground = foot.ground.map_or_else(
                || "no ground in reach".to_owned(),
                |ground| {
                    format!(
                        "ground {:+.3} m, slope {:.0} deg",
                        ground.height,
                        ground.normal.angle_between(Vec3::Y).to_degrees()
                    )
                },
            );
            let _ = writeln!(
                out,
                "{name:<18} {ground}, moved {:+.3} m, planted {:.2}{}",
                foot.offset,
                foot.planted,
                if foot.short > 0.005 {
                    ", NOT REACHED"
                } else {
                    ""
                }
            );
        }
    }
    if let Some(reached) = reached {
        for (name, hand) in [("left hand", reached.left), ("right hand", reached.right)] {
            if let Some(hand) = hand {
                let _ = writeln!(
                    out,
                    "{name:<18} {:.1} mm from its target, {:.1} deg off its grip",
                    hand.short * 1000.0,
                    hand.turned_short.to_degrees()
                );
            }
        }
    }
    if let Some(note) = note {
        let _ = writeln!(out, "hands              {}", note.0);
    }
}
