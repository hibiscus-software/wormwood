/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Weapon tab's readout of the hold and the aim (handoff W3): the
//! hold, the aim blend, how far the sight line is from the view, the
//! camera's offset against its caps, how far each hand is from its
//! target (and the furthest it has been at the eye, handoff W3a), the
//! muzzle's cast, and a switch for each correction that is
//! laid over the takes ([`Corrections`]). Drawn under the tab's own
//! widgets (`weapon::debug`).

use bevy::prelude::*;
use bevy_mod_imgui::ImguiContext;
use imgui::TreeNodeFlags;

use super::{
    Corrections,
    aim::SightLine,
    effects::{Counts, Effects, impact::Marks},
    grip::{RifleGrip, SIGHTED_MISS},
    held::HeldRifle,
    muzzle::{Bore, MuzzleBlock},
    reach::ToHand,
    recoil::Recoils,
};
use crate::{
    character::{ik::hands::HandsReached, procedural::Posed},
    debug::panel::{self, PanelSystems},
    input::OpenPanel,
    inventory::instance::Holder,
    player::{
        Movement, Player, PlayerCamera, SIGHT_OFFSET_MOST, Stance, weapon::state::WeaponState,
    },
    weapon::held::Bearer,
};

/// How far a sight line is from a view: the angle between them,
/// degrees, and how far the eye is from the line, metres. All in one
/// space.
pub fn sight_error(near: Vec3, along: Vec3, eye: Vec3, forward: Vec3) -> (f32, f32) {
    let along = along.normalize_or_zero();
    let angle = along.angle_between(forward).to_degrees();
    let to_eye = eye - near;
    let off = (to_eye - along * to_eye.dot(along)).length();
    (angle, off)
}

type BodyNow<'a> = (
    Entity,
    &'a Posed,
    Option<&'a HandsReached>,
    Option<&'a MuzzleBlock>,
    Option<&'a RifleGrip>,
    &'a Bearer,
);

type RifleNow<'a> = (
    &'a HeldRifle,
    &'a GlobalTransform,
    Option<&'a SightLine>,
    Option<&'a Bore>,
    &'a ToHand,
);

fn draw(
    mut context: NonSendMut<ImguiContext>,
    (open, movement): (Res<OpenPanel>, Res<Movement>),
    mut corrections: ResMut<Corrections>,
    player: Single<(&WeaponState, &Stance, &Holder), With<Player>>,
    camera: Query<&GlobalTransform, With<PlayerCamera>>,
    body: Query<BodyNow>,
    rifles: Query<RifleNow>,
) {
    let (state, stance, holder) = *player;
    let mut next = *corrections;
    panel::tab(&mut context, &open, OpenPanel::Weapon, |ui| {
        if !ui.collapsing_header("Hold and aim", TreeNodeFlags::DEFAULT_OPEN) {
            return;
        }
        ui.text(format!(
            "hold {}   up {:.2}   aim {:.2}   {}{}",
            state.hold.unwrap_or("none"),
            state.up,
            state.aim,
            state.fire_mode.map_or("no selector", |mode| mode.label()),
            if state.muzzle_blocked {
                "   MUZZLE BLOCKED"
            } else {
                ""
            },
        ));
        let Some((body, posed, reached, block, grip, _)) =
            body.iter().find(|(.., bearer)| bearer.holder == *holder)
        else {
            ui.text_disabled("no body");
            return;
        };
        let rifle = rifles
            .iter()
            .find(|(held, ..)| held.holder == body && held.up >= 1.0);
        // The sight line against the view, as both were last frame.
        match (rifle, camera.iter().next()) {
            (Some((_, placed, Some(line), ..)), Some(view)) => {
                let (angle, off) = sight_error(
                    placed.transform_point(line.eye),
                    placed.affine().transform_vector3(line.along),
                    view.translation(),
                    view.forward().as_vec3(),
                );
                ui.text(format!(
                    "sight line: {angle:.2} deg from the view, {:.1} mm from the eye's line ({})",
                    off * 1000.0,
                    if line.sights > 0.5 { "sights" } else { "rail" },
                ));
            }
            _ => ui.text_disabled("sight line: none"),
        }
        // The camera's own shift with the look, against its caps, and
        // what the aiming eye adds.
        let reach = &movement.pose.aim.eye;
        let shift = posed.aim_shift;
        let offset = movement.sight.offset(stance.height) * state.aim;
        ui.text(format!(
            "camera: aside {:.0} of {:.0} mm, up {:+.0} of {:.0} mm; aiming eye right {:+.0} up {:+.0} back {:+.0} mm (at most {:.0})",
            shift.with_y(0.0).length() * 1000.0,
            reach.aside * 1000.0,
            shift.y * 1000.0,
            reach.up * 1000.0,
            offset.x * 1000.0,
            offset.y * 1000.0,
            offset.z * 1000.0,
            SIGHT_OFFSET_MOST * 1000.0,
        ));
        let hand = |name: &str, hand: Option<crate::character::ik::hands::Reached>| match hand {
            Some(hand) => format!(
                "{name} {:.1} mm, {:.1} deg short",
                hand.short * 1000.0,
                hand.turned_short.to_degrees()
            ),
            None => format!("{name} free"),
        };
        ui.text(format!(
            "hands: {}; {}",
            hand("left", reached.and_then(|reached| reached.left)),
            hand("right", reached.and_then(|reached| reached.right)),
        ));
        // The furthest each hand has been from its grip at the eye.
        let [left, right] = grip.map_or([0.0; 2], |grip| grip.sighted_miss);
        let missed = format!(
            "at the eye, at most: left {:.1} mm, right {:.1} mm",
            left * 1000.0,
            right * 1000.0
        );
        if left.max(right) > SIGHTED_MISS {
            ui.text_colored(
                [1.0, 0.45, 0.3, 1.0],
                format!(
                    "{missed}   MISSED (more than {:.0} mm, logged)",
                    SIGHTED_MISS * 1000.0
                ),
            );
        } else {
            ui.text(missed);
        }
        let block = block.copied().unwrap_or_default();
        ui.text(format!(
            "muzzle: {:.0}% of {:.0} mm blocked, back {:.0} mm, tipped {:.1} deg",
            block.share * 100.0,
            rifle
                .and_then(|(_, _, _, bore, _)| bore)
                .map_or(0.0, |bore| bore.fore() * 1000.0),
            block.back * 1000.0,
            block.tip.to_degrees(),
        ));
        match rifle.and_then(|(.., to_hand)| to_hand.0) {
            Some(bring) => ui.text(format!(
                "to the left hand: back {:.0} mm, tipped {:.1} deg, {:.0} mm short",
                bring.back * 1000.0,
                bring.tip.to_degrees(),
                bring.short * 1000.0,
            )),
            None => ui.text_disabled("to the left hand: no reach"),
        }
        ui.separator();
        ui.checkbox("hands on the weapon", &mut next.hands);
        ui.same_line();
        ui.checkbox("grips on fitted parts", &mut next.grips);
        ui.checkbox("sights on the view", &mut next.sight_line);
        ui.same_line();
        ui.checkbox("aiming eye", &mut next.view_offset);
        ui.same_line();
        ui.checkbox("muzzle clearance", &mut next.muzzle);
        ui.same_line();
        ui.checkbox("rifle to the hand", &mut next.reach);
        ui.same_line();
        ui.checkbox("low ready", &mut next.ready);
        ui.checkbox("recoil", &mut next.recoil);
        ui.same_line();
        ui.checkbox("view kick", &mut next.view_kick);
        ui.same_line();
        ui.checkbox("sway", &mut next.sway);
        ui.same_line();
        ui.checkbox("bob", &mut next.bob);
        ui.same_line();
        ui.checkbox("lag", &mut next.lag);
        ui.checkbox("flash", &mut next.flash);
        ui.same_line();
        ui.checkbox("smoke", &mut next.smoke);
        ui.same_line();
        ui.checkbox("impacts", &mut next.impacts);
    });
    if *corrections != next {
        *corrections = next;
    }
}

/// The Weapon tab's readout of the recoil and the effects (handoff
/// W5): what the last shot of the weapon in the hands came to, how far
/// its burst has climbed, and how much of each effect there is.
fn draw_shots(
    mut context: NonSendMut<ImguiContext>,
    open: Res<OpenPanel>,
    player: Single<&Holder, With<Player>>,
    body: Query<(Entity, &Bearer)>,
    rifles: Query<&HeldRifle>,
    (recoils, counts): (Res<Recoils>, Res<Counts>),
    (mut effects, mut marks): (ResMut<Effects>, ResMut<Marks>),
) {
    let holder = *player;
    let mut clear = false;
    panel::tab(&mut context, &open, OpenPanel::Weapon, |ui| {
        if !ui.collapsing_header("Recoil and effects", TreeNodeFlags::DEFAULT_OPEN) {
            return;
        }
        let recoil = body
            .iter()
            .find(|(_, bearer)| bearer.holder == *holder)
            .and_then(|(body, _)| {
                rifles
                    .iter()
                    .find(|held| held.holder == body && held.up >= 1.0)
            })
            .and_then(|held| held.weapon)
            .and_then(|(weapon, _)| recoils.get(weapon));
        match recoil {
            Some(recoil) => {
                let last = recoil.last();
                ui.text(format!(
                    "last shot: {:.2} N s   kick {:.2} m/s   rise {:.2} deg   turn {:+.2} deg",
                    last.impulse, last.kick_ms, last.rise, last.turn
                ));
                ui.text(format!(
                    "burst: the look has climbed {:.2} deg, {:+.2} deg to the right",
                    recoil.climbed.x, recoil.climbed.y
                ));
            }
            None => ui.text_disabled("no shot from the weapon in the hands yet"),
        }
        ui.text(format!(
            "quads: {} glow of {}, {} dust of {}   lights {}   marks {} of {}",
            counts.glow,
            effects.glow.most(),
            counts.dust,
            effects.dust.most(),
            counts.lights,
            counts.marks,
            marks.most(),
        ));
        clear = ui.button("Clear effects and marks");
    });
    if clear {
        effects.glow.clear();
        effects.dust.clear();
        marks.clear();
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Update,
        (draw, draw_shots)
            .chain()
            .in_set(PanelSystems::Tabs)
            .after(super::debug::TabDrawn),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sight_error_is_an_angle_and_a_distance() {
        let (angle, off) = sight_error(
            Vec3::new(0.0, 0.0, -0.1),
            Vec3::NEG_Z,
            Vec3::ZERO,
            Vec3::NEG_Z,
        );
        assert!(angle.abs() < 1e-3 && off.abs() < 1e-6);
        let (angle, off) = sight_error(
            Vec3::new(0.003, 0.0, -0.1),
            Vec3::new(0.0, 1.0_f32.to_radians().tan(), -1.0),
            Vec3::ZERO,
            Vec3::NEG_Z,
        );
        assert!((angle - 1.0).abs() < 1e-3, "{angle}");
        assert!((off - 0.003).abs() < 3e-3, "{off}");
    }
}
