/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The upper body section of the character tab (handoff 12): each
//! procedural layer and each solver on or off, lines drawn for what the
//! feet and hands are doing, and a hand target that can be moved about
//! to try the arm solver on either body.

use bevy::prelude::*;
use imgui::{SliderFlags, Ui};

use super::Inspected;
use crate::character::{
    ik::{
        Footing,
        hands::{HandNote, HandTarget, HandTargets, HandsReached},
    },
    procedural::{Layers, PoseTuning, Posed, UpperBody},
    skeleton::{BodyMeasurements, Side},
};

/// How far from the chest the hand target can be put along an axis,
/// metres.
const TARGET_REACH: f32 = 1.0;
/// Half the length of a mark, metres.
const MARK: f32 = 0.04;

/// What a change to the section's controls asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Asked {
    /// These layers and solvers on.
    Layers(Layers),
    /// The lines drawn, or not.
    Lines(bool),
    /// The hand target for these hands.
    Target(TargetFor),
    /// The hand target here, from the chest.
    At(Vec3),
}

/// The hands the debug target is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum TargetFor {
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

/// The section's controls: the layers and solvers, the lines, and the
/// hand target. `lines` is whether the lines are drawn now.
pub(super) fn controls(
    ui: &Ui,
    review: &UpperReview,
    upper: Option<&UpperBody>,
    lines: bool,
) -> Option<Asked> {
    let mut asked = None;
    let _id = ui.push_id("upper");
    match upper {
        Some(upper) => {
            let mut layers = upper.layers;
            ui.text("layers");
            ui.same_line();
            ui.checkbox("lean", &mut layers.lean);
            ui.same_line();
            ui.checkbox("aim", &mut layers.aim);
            ui.same_line();
            ui.checkbox("breathing", &mut layers.breathing);
            ui.text("solvers");
            ui.same_line();
            ui.checkbox("feet", &mut layers.feet);
            ui.same_line();
            ui.checkbox("hands", &mut layers.hands);
            if layers != upper.layers {
                asked = Some(Asked::Layers(layers));
            }
        }
        None => ui.text_disabled("this character has no upper body layers"),
    }
    let mut drawn = lines;
    if ui.checkbox("lines of the feet and hands drawn", &mut drawn) {
        asked = Some(Asked::Lines(drawn));
    }
    ui.text("hand target");
    for (name, target) in [
        ("off", TargetFor::Off),
        ("left hand", TargetFor::Left),
        ("right hand", TargetFor::Right),
        ("both hands", TargetFor::Both),
    ] {
        ui.same_line();
        if ui.radio_button_bool(name, review.target == target) {
            asked = Some(Asked::Target(target));
        }
    }
    let mut at = review.at;
    for (axis, name) in ["target to the side", "target up", "target forward"]
        .into_iter()
        .enumerate()
    {
        ui.slider_config(name, -TARGET_REACH, TARGET_REACH)
            .display_format("%+.2f m from the chest")
            .flags(SliderFlags::ALWAYS_CLAMP)
            .build(&mut at[axis]);
    }
    if at != review.at {
        asked = Some(Asked::At(at));
    }
    asked
}

/// Does what was asked of the section.
pub(super) fn apply(
    review: &mut UpperReview,
    upper: Option<Mut<UpperBody>>,
    store: &mut GizmoConfigStore,
    asked: Asked,
) {
    match asked {
        Asked::Layers(layers) => {
            if let Some(mut upper) = upper {
                upper.layers = layers;
            }
        }
        Asked::Lines(drawn) => store.config_mut::<UpperGizmos>().0.enabled = drawn,
        Asked::Target(target) => review.target = target,
        Asked::At(at) => {
            review.at = at.clamp(Vec3::splat(-TARGET_REACH), Vec3::splat(TARGET_REACH));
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

/// What the upper body is doing: a label and what to say of it, for
/// each line.
pub(super) fn describe(
    tuning: Option<&PoseTuning>,
    (upper, posed): (Option<&UpperBody>, Option<&Posed>),
    footing: Option<&Footing>,
    (reached, note): (Option<&HandsReached>, Option<&HandNote>),
) -> Vec<(&'static str, String)> {
    let mut lines = Vec::new();
    if let Some(upper) = upper {
        lines.push((
            "upper body",
            format!(
                "lean {:+.1} deg for {:.2} m, look {:+.1} up {:+.1} left, breath {:.0}/min",
                upper.lean.to_degrees(),
                upper.lean_reach,
                upper.pitch.to_degrees(),
                upper.yaw.to_degrees(),
                upper.breath_rate
            ),
        ));
    }
    if let (Some(tuning), Some(upper)) = (tuning, upper) {
        let pitch = tuning.aim.pitch.at(upper.crouch, upper.lying);
        let spine: f32 = pitch.spine.iter().sum();
        let held: f32 = tuning.aim.held.at(upper.crouch, upper.lying).iter().sum();
        lines.push((
            "aim shares",
            format!(
                "spine {spine:.2}, neck {:.2}, head {:.2} (a rifle: spine {held:.2}, the rest the head's and the arms')",
                pitch.neck, pitch.head
            ),
        ));
    }
    if let Some(posed) = posed {
        let shift = posed.lean_shift;
        lines.push((
            "lean moved eyes",
            format!(
                "{:+.3} m to its left, {:+.3} up, {:+.3} forward",
                shift.x, shift.y, shift.z
            ),
        ));
        let shift = posed.settled;
        lines.push((
            "eyes settled",
            format!(
                "{:+.3} m to its left, {:+.3} up, {:+.3} forward",
                shift.x, shift.y, shift.z
            ),
        ));
        let shift = posed.aim_shift;
        let kept = tuning.map_or(shift, |tuning| tuning.aim.eye.cap(shift));
        lines.push((
            "look carried eyes",
            format!(
                "{:+.3} m to its left, {:+.3} up, {:+.3} forward; the view takes {:+.3}, {:+.3}, {:+.3}",
                shift.x, shift.y, shift.z, kept.x, kept.y, kept.z
            ),
        ));
    }
    if let Some(footing) = footing {
        lines.push((
            "feet",
            format!(
                "weight {:.2}, hips {:+.3} m",
                footing.weight, footing.pelvis
            ),
        ));
        for (name, foot) in ["left foot", "right foot"].into_iter().zip(&footing.feet) {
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
            lines.push((
                name,
                format!(
                    "{ground}, moved {:+.3} m, planted {:.2}{}",
                    foot.offset,
                    foot.planted,
                    if foot.short > 0.005 {
                        ", NOT REACHED"
                    } else {
                        ""
                    }
                ),
            ));
        }
    }
    if let Some(reached) = reached {
        for (name, hand) in [("left hand", reached.left), ("right hand", reached.right)] {
            if let Some(hand) = hand {
                lines.push((
                    name,
                    format!(
                        "{:.1} mm from its target, {:.1} deg off its grip",
                        hand.short * 1000.0,
                        hand.turned_short.to_degrees()
                    ),
                ));
            }
        }
    }
    if let Some(note) = note {
        lines.push(("hands", note.0.clone()));
    }
    lines
}

#[cfg(test)]
mod tests {
    use bevy::gizmos::config::GizmoConfig;

    use super::*;

    /// A change is made where it was asked for and nowhere else, and the
    /// hand target stays in reach of the chest.
    #[test]
    fn what_is_asked_is_done() {
        let mut review = UpperReview::default();
        let mut store = GizmoConfigStore::default();
        store.insert(GizmoConfig::default(), UpperGizmos);

        apply(&mut review, None, &mut store, Asked::Lines(true));
        assert!(store.config::<UpperGizmos>().0.enabled);
        apply(&mut review, None, &mut store, Asked::Lines(false));
        assert!(!store.config::<UpperGizmos>().0.enabled);

        apply(
            &mut review,
            None,
            &mut store,
            Asked::Target(TargetFor::Both),
        );
        assert_eq!(review.target, TargetFor::Both);

        let before = review.at;
        apply(
            &mut review,
            None,
            &mut store,
            Asked::At(Vec3::new(0.3, -4.0, 4.0)),
        );
        assert_ne!(review.at, before);
        assert_eq!(review.at, Vec3::new(0.3, -TARGET_REACH, TARGET_REACH));
    }
}
