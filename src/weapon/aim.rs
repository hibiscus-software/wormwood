/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Bringing a weapon to the eye (handoff W3): how far it has come
//! ([`AimBlend`]) and which holds of the rifle takes that makes
//! ([`holds`]). Whoever owns a character moves the blend on and writes
//! the holds to its rifle layer; the player does in `player::weapon`.
//!
//! | Situation | Hold |
//! |---|---|
//! | Weapon up, not aiming | `Ready`, at every height on the feet |
//! | Aiming, standing | `Sight` |
//! | Aiming, crouched | `CrouchSight`, by the crouch height |
//! | Prone | `ProneSight`, the whole body, aiming or not |
//!
//! The times are data (`assets/data/weapon_aim.ron`, and the weapon's
//! own `aim_seconds`).
//!
//! At the eye the rifle is placed from the view, not from the posed
//! body ([`aimed`]): the line its parts say the eye looks along
//! ([`SightLine`]: from the rear aperture through the front post, or
//! along the top rail when a sight is folded or missing) is laid on the
//! line through the eye along the view ([`AimView`]), the rear sight the
//! weapon's own eye relief in front of the eye (`eye_relief_m` in
//! `items/weapons.ron`, the same on every body). The hands are then solved to it
//! (`weapon::grip`). The view is never moved to the rifle.
//!
//! In first person the ready hold is placed from the view as well
//! ([`ReadyAt`], handoff W3a): low and to the right, the muzzle under
//! the middle of the view, so that a rifle that is not aimed does not
//! look aimed. The aim blend takes it from there to the eye. In third
//! person it is where the `Ready` take has it.

use bevy::prelude::*;
use serde::Deserialize;

use super::{
    carry::ease,
    held::HeldRifle,
    muzzle::{Bore, MuzzleTuning},
    reach::ReachTuning,
};
use crate::{
    character::animation::rifle::{Grips, RifleMotion, TakeId},
    core::tiered_textures::on_disk,
    inventory::{
        Definitions,
        model::{Assembly, ModelSystems, Spec, contacts},
    },
};

/// The contact points the eye goes by (`items/weapons.ron`).
pub const APERTURE: &str = "aperture";
pub const POST: &str = "post";
pub const RAIL_LINE: &str = "rail_line";
/// The state of a sight that is folded at its rest value.
const LEAF: &str = "leaf";

const AIM_FILE: &str = "data/weapon_aim.ron";

/// The holds of the rifle takes, by name.
pub const READY: &str = "Ready";
pub const SIGHT: &str = "Sight";
pub const CROUCH_SIGHT: &str = "CrouchSight";
pub const PRONE_SIGHT: &str = "ProneSight";

#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AimTuning {
    /// Seconds from the eye back to the ready.
    pub back_s: f32,
    /// The field of view through raised sights, as a share of the
    /// setting's.
    pub fov: f32,
    /// Where the rifle is held ready in first person.
    pub ready_offset: ReadyTuning,
    /// Where the rifle is fired from without aiming (handoff W5).
    pub point_fire: PointFire,
    /// Seconds the trigger finger takes from one pose to the next.
    pub finger_s: f32,
    /// Seconds the sight line takes to change when a sight is folded
    /// or raised.
    pub line_s: f32,
    /// Seconds the left hand takes to go to a part it works, and to
    /// come back.
    pub part_reach_s: f32,
    /// Seconds it stays on the part.
    pub part_hold_s: f32,
    /// The rifle coming to a hand that reaches for a part of it.
    pub reach: ReachTuning,
    /// The muzzle and the world.
    pub muzzle: MuzzleTuning,
}

impl AimTuning {
    pub fn load() -> Self {
        let path = on_disk(AIM_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        assert!(
            tuning.back_s > 0.0
                && tuning.line_s > 0.0
                && tuning.part_reach_s > 0.0
                && tuning.part_hold_s >= 0.0,
            "{AIM_FILE}: lowering a weapon and changing its sight line take time"
        );
        assert!(
            tuning.point_fire.raise_s > 0.0
                && tuning.point_fire.lower_s > 0.0
                && tuning.point_fire.hold_s >= 0.0
                && tuning.point_fire.meet_m > 1.0
                && tuning.finger_s > 0.0,
            "{AIM_FILE}: point_fire's times and finger_s are above zero, meet_m over a metre"
        );
        tuning.muzzle.check(AIM_FILE);
        tuning.reach.check(AIM_FILE);
        assert!(
            (0.1..=1.0).contains(&tuning.fov),
            "{AIM_FILE}: fov is a share of the view, 0.1 to 1"
        );
        tuning
    }
}

#[cfg(test)]
impl AimTuning {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(include_str!("../../assets/data/weapon_aim.ron"), AIM_FILE)
    }
}

/// Where a rifle is held ready from a view (`ready_offset` in
/// `weapon_aim.ron`, handoff W3a).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadyAt {
    /// Where the rifle's own origin is from the eye: metres to the
    /// right, up and forward, in the view's frame.
    pub at: Vec3,
    /// How its muzzle is turned from the view line, degrees: up, to the
    /// left, and its top over to the left.
    pub pitch: f32,
    pub yaw: f32,
    pub roll: f32,
}

impl ReadyAt {
    /// The rifle held so from a view, in the space the view is in.
    pub fn place(&self, view: &AimView) -> Transform {
        // The view looks down its own -Z, its right +X.
        let turn = Quat::from_rotation_y(self.yaw.to_radians())
            * Quat::from_rotation_x(self.pitch.to_radians())
            * Quat::from_rotation_z(self.roll.to_radians());
        Transform {
            translation: view.eye + view.turn * Vec3::new(self.at.x, self.at.y, -self.at.z),
            rotation: (view.turn * turn).normalize(),
            scale: Vec3::ONE,
        }
    }
}

/// Where a rifle is fired from when it is not aimed (`point_fire` in
/// `weapon_aim.ron`, handoff W5): the low ready points at the ground, so
/// a press of the trigger brings the rifle here first, level, its bore
/// on the view's middle some way out.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PointFire {
    /// Where the rifle's own origin is from the eye: metres to the
    /// right, up and forward, in the view's frame.
    pub at: Vec3,
    /// How far out the bore meets the middle of the view, metres.
    pub meet_m: f32,
    /// Seconds from the low ready to here, here after the last shot, and
    /// back down.
    pub raise_s: f32,
    pub hold_s: f32,
    pub lower_s: f32,
}

impl PointFire {
    /// The rifle held so from a view, in the space the view is in: its
    /// bore through the point `meet_m` along the view's middle. Without
    /// a bore it is level along the view.
    pub fn place(&self, view: &AimView, bore: Option<&Bore>) -> Transform {
        let at = Vec3::new(self.at.x, self.at.y, -self.at.z);
        let meet = Vec3::NEG_Z * self.meet_m;
        let mut turn = Quat::IDENTITY;
        if let Some(bore) = bore {
            let along = (bore.muzzle - bore.pivot).normalize_or(Vec3::NEG_Z);
            // The bore is beside the origin, so the turn moves it: a few
            // rounds settle it.
            for _ in 0..4 {
                let to = (meet - (at + turn * bore.pivot)).normalize_or(Vec3::NEG_Z);
                turn = Quat::from_rotation_arc(along, to);
            }
        }
        Transform {
            translation: view.eye + view.turn * at,
            rotation: (view.turn * turn).normalize(),
            scale: Vec3::ONE,
        }
    }
}

/// The ready hold in first person, by the stance.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadyTuning {
    pub standing: ReadyAt,
    pub crouched: ReadyAt,
}

impl ReadyTuning {
    /// At a crouch height: 0 standing, 1 the lowest crouch.
    pub fn at(&self, crouch: f32) -> ReadyAt {
        let t = crouch.clamp(0.0, 1.0);
        let (a, b) = (self.standing, self.crouched);
        ReadyAt {
            at: a.at.lerp(b.at, t),
            pitch: a.pitch + (b.pitch - a.pitch) * t,
            yaw: a.yaw + (b.yaw - a.yaw) * t,
            roll: a.roll + (b.roll - a.roll) * t,
        }
    }
}

/// How far a weapon is on its way to the eye.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct AimBlend {
    /// The aim is on: asked for, and nothing stops it.
    pub on: bool,
    /// The share of the time to the eye that has passed, 0 to 1.
    pub progress: f32,
}

impl AimBlend {
    /// Moves it on by `dt` seconds toward the eye or back: `to_eye_s`
    /// seconds all the way up, `back_s` all the way down.
    pub fn step(&mut self, on: bool, to_eye_s: f32, back_s: f32, dt: f32) {
        self.on = on;
        let rate = if on {
            1.0 / to_eye_s.max(1e-3)
        } else {
            -1.0 / back_s.max(1e-3)
        };
        self.progress = (self.progress + rate * dt).clamp(0.0, 1.0);
    }

    /// The share of the pose and of the view that is down the sights,
    /// eased at both ends.
    pub fn blend(&self) -> f32 {
        ease(self.progress)
    }
}

/// The line the eye looks along over a weapon, in the weapon's own
/// space.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct SightLine {
    /// The point of it nearest the eye: the middle of the rear
    /// aperture, or a point over the back of the rail.
    pub eye: Vec3,
    /// The way it runs, away from the eye.
    pub along: Vec3,
    /// How much it is the line of raised sights, 0 to 1; the rest is the
    /// rail's.
    pub sights: f32,
    /// How far in front of the eye `eye` is held, metres: the weapon's
    /// own.
    pub relief: f32,
}

/// The eye relief of a thing that is not a weapon, metres.
const RELIEF: f32 = 0.09;

impl SightLine {
    /// The line of a thing put together so, once nothing on it is
    /// moving: through its sights if it has a rear and a front one and
    /// both are up, or else along its rail; nothing for a thing with
    /// neither.
    pub fn of(spec: &Spec, defs: &Definitions) -> Option<Self> {
        let all = contacts(spec, defs);
        let find = |name: &str| all.iter().find(|reach| reach.name == name);
        let relief = spec
            .parts
            .first()
            .and_then(|root| defs.get(root.def).weapon.as_ref())
            .map_or(RELIEF, |weapon| weapon.eye_relief_m);
        // A sight is up unless it has a leaf and the leaf is down.
        let up = |part: usize| {
            let part = &spec.parts[part];
            defs.get(part.def)
                .state(LEAF)
                .is_none_or(|state| part.states[usize::from(state)] != 0)
        };
        if let (Some(aperture), Some(post)) = (find(APERTURE), find(POST))
            && up(aperture.part)
            && up(post.part)
        {
            let eye = Vec3::from(aperture.at.translation);
            let along = (Vec3::from(post.at.translation) - eye).try_normalize()?;
            return Some(Self {
                eye,
                along,
                sights: 1.0,
                relief,
            });
        }
        let rail = find(RAIL_LINE)?;
        Some(Self {
            eye: rail.at.translation.into(),
            along: rail.at.transform_vector3(Vec3::NEG_Z).try_normalize()?,
            sights: 0.0,
            relief,
        })
    }

    /// This line gone toward `to` by `share`.
    pub fn toward(&self, to: &Self, share: f32) -> Self {
        Self {
            eye: self.eye.lerp(to.eye, share),
            along: self.along.lerp(to.along, share).normalize_or(to.along),
            sights: self.sights + (to.sights - self.sights) * share,
            relief: self.relief + (to.relief - self.relief) * share,
        }
    }
}

/// The line a weapon's parts give it now, which [`SightLine`] follows.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct SightLineWanted(pub SightLine);

/// Where a character with a weapon at the eye looks from, by whoever
/// owns the character, in the character's own space: the rifle is
/// placed on it by `blend`.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct AimView {
    /// The eye.
    pub eye: Vec3,
    /// How the view is turned: it looks down its own -Z.
    pub turn: Quat,
    /// The share of the way to the eye the weapon has come, eased.
    pub blend: f32,
    /// How much the ready hold is the first-person one, placed from
    /// this view (`ready_offset`): 1 in first person on the feet, 0 in
    /// third person and lying down.
    pub low: f32,
    /// The crouch height: 0 standing, 1 the lowest crouch.
    pub crouch: f32,
    /// How much of the way from the low ready to where it is fired from
    /// without aiming the rifle is (`point_fire`), eased.
    pub point: f32,
}

/// Where a rifle that is in the hands at `in_hands` is at the eye: its
/// sight line on the view's, the near end of it the line's relief in
/// front of the eye, and otherwise turned as the hands have it (a rifle
/// canted with a lean stays canted). Everything in the character's own
/// space.
pub fn aimed(in_hands: Transform, line: &SightLine, view: &AimView) -> Transform {
    let ahead = view.turn * Vec3::NEG_Z;
    let now = in_hands.rotation * line.along;
    let rotation = (Quat::from_rotation_arc(now, ahead) * in_hands.rotation).normalize();
    Transform {
        translation: view.eye + ahead * line.relief - rotation * line.eye,
        rotation,
        scale: Vec3::ONE,
    }
}

/// A rifle `share` of the way from the hands' place for it to the
/// eye's.
pub fn brought(in_hands: Transform, aimed: Transform, share: f32) -> Transform {
    let share = share.clamp(0.0, 1.0);
    Transform {
        translation: in_hands.translation.lerp(aimed.translation, share),
        rotation: in_hands.rotation.slerp(aimed.rotation, share),
        scale: Vec3::ONE,
    }
}

type Lined<'a> = (
    Entity,
    &'a Assembly,
    Option<&'a SightLineWanted>,
    Option<&'a SightLine>,
);

/// Works out each held weapon's sight line when it is given and
/// whenever what is fitted to it, or how its parts are set, changes.
fn find_lines(
    mut commands: Commands,
    defs: Res<Definitions>,
    rifles: Query<Lined, (With<HeldRifle>, Changed<Assembly>)>,
) {
    for (rifle, assembly, wanted, now) in &rifles {
        let Some(line) = SightLine::of(&assembly.spec, &defs) else {
            if wanted.is_some() {
                commands
                    .entity(rifle)
                    .remove::<(SightLineWanted, SightLine)>();
            }
            continue;
        };
        if wanted.map(|wanted| wanted.0) != Some(line) {
            commands.entity(rifle).insert(SightLineWanted(line));
        }
        // The first one is where it is at once.
        if now.is_none() {
            commands.entity(rifle).insert(line);
        }
    }
}

/// Moves each sight line toward the one its weapon's parts give it.
fn follow_lines(
    time: Res<Time>,
    tuning: Res<AimTuning>,
    mut rifles: Query<(&SightLineWanted, &mut SightLine)>,
) {
    for (wanted, mut line) in &mut rifles {
        if *line == wanted.0 {
            continue;
        }
        // Straight there at an even rate, all of the way in `line_s`.
        let step = time.delta_secs() / tuning.line_s;
        let left = (wanted.0.eye - line.eye).length() / 0.02
            + (wanted.0.sights - line.sights).abs()
            + line.along.angle_between(wanted.0.along) / 0.05;
        *line = if left <= step {
            wanted.0
        } else {
            line.toward(&wanted.0, step / left)
        };
    }
}

pub(super) fn build(app: &mut App) {
    app.insert_resource(AimTuning::load()).add_systems(
        Update,
        (find_lines.after(ModelSystems), follow_lines).chain(),
    );
}

/// The share of the rifle layer each hold has: `aim` the aim blend,
/// `crouch` the stance (0 standing, 1 the lowest crouch), `prone` how
/// far down the body is lying (1 prone). They add up to one.
pub fn holds(aim: f32, crouch: f32, prone: f32) -> [(&'static str, f32); 4] {
    let (aim, crouch, prone) = (
        aim.clamp(0.0, 1.0),
        crouch.clamp(0.0, 1.0),
        prone.clamp(0.0, 1.0),
    );
    let up = 1.0 - prone;
    [
        (READY, up * (1.0 - aim)),
        (SIGHT, up * aim * (1.0 - crouch)),
        (CROUCH_SIGHT, up * aim * crouch),
        (PRONE_SIGHT, prone),
    ]
}

/// The hold of a sprint with the rifle in the hands (handoff W4b).
pub const SPRINT_HOLD: &str = super::reload::SPRINT_HOLD;

/// The holds of a weapon that is `sprint` of the way to the sprint's
/// hold: the others give that share of the layer up to it.
pub fn at_a_sprint(holds: Vec<(&'static str, f32)>, sprint: f32) -> Vec<(&'static str, f32)> {
    let sprint = sprint.clamp(0.0, 1.0);
    if sprint <= 0.0 || holds.is_empty() {
        return holds;
    }
    let mut out: Vec<_> = holds
        .into_iter()
        .map(|(hold, share)| (hold, share * (1.0 - sprint)))
        .filter(|(_, share)| *share > 0.0)
        .collect();
    out.push((SPRINT_HOLD, sprint));
    out
}

/// Seconds a hold takes to give way to its twin when a foregrip is
/// fitted to the weapon in the hands or taken off it (handoff 12c).
pub const BARE_BLEND_S: f32 = 0.2;

/// The holds of a weapon that is `bare` of the way to having no
/// foregrip: each hold shares its part of the layer with its `_Bare`
/// twin, which has the body's own pose for a hand on the handguard.
pub fn with_bare(motion: &RifleMotion, holds: &[(TakeId, f32)], bare: f32) -> Vec<(TakeId, f32)> {
    let bare = bare.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(holds.len() * 2);
    for (hold, share) in holds {
        match Grips::bare_of(motion, *hold) {
            Some(twin) => out.extend([(*hold, share * (1.0 - bare)), (twin, share * bare)]),
            None => out.push((*hold, *share)),
        }
    }
    out.retain(|(_, share)| *share > 0.0);
    out
}

/// As `held::check_systems`.
#[cfg(test)]
pub fn check_systems(world: &mut World) {
    use bevy::ecs::system::IntoSystem;
    IntoSystem::into_system(find_lines).initialize(world);
    IntoSystem::into_system(follow_lines).initialize(world);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The holds table of the handoff, and all of the layer between
    /// them whatever the blend.
    #[test]
    fn the_holds_are_the_table() {
        let of = |aim, crouch, prone| holds(aim, crouch, prone).map(|(_, share)| share);
        assert_eq!(of(0.0, 0.0, 0.0), [1.0, 0.0, 0.0, 0.0]);
        // Not aiming it is the ready at every crouch height.
        assert_eq!(of(0.0, 0.7, 0.0), [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(of(1.0, 0.0, 0.0), [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(of(1.0, 1.0, 0.0), [0.0, 0.0, 1.0, 0.0]);
        // Half way down the two sighted holds share it.
        assert_eq!(of(1.0, 0.5, 0.0), [0.0, 0.5, 0.5, 0.0]);
        // Prone is the whole body's take, aiming or not.
        assert_eq!(of(0.0, 0.0, 1.0), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(of(1.0, 0.3, 1.0), [0.0, 0.0, 0.0, 1.0]);
        for step in 0..=1000 {
            let t = step as f32 / 1000.0;
            let total: f32 = of(t, (t * 7.0).fract(), (t * 3.0).fract()).iter().sum();
            assert!((total - 1.0).abs() < 1e-5);
        }
    }

    /// To the eye in the weapon's time and back in the file's, eased,
    /// with no jump on the way and none when it turns round.
    #[test]
    fn the_blend_takes_its_time() {
        let tuning = AimTuning::from_repository();
        assert_eq!(tuning.back_s, 0.25);
        let mut aim = AimBlend::default();
        let dt = 1.0 / 240.0;
        let mut last = 0.0;
        let mut took = 0.0;
        while aim.progress < 1.0 {
            aim.step(true, 0.25, tuning.back_s, dt);
            took += dt;
            assert!(aim.blend() >= last && aim.blend() - last < 0.04);
            last = aim.blend();
        }
        assert!((took - 0.25).abs() < 0.01, "{took}");
        assert_eq!(aim.blend(), 1.0);
        took = 0.0;
        while aim.progress > 0.0 {
            aim.step(false, 0.25, tuning.back_s, dt);
            took += dt;
            assert!(aim.blend() <= last && last - aim.blend() < 0.04);
            last = aim.blend();
        }
        assert!((took - 0.25).abs() < 0.01, "{took}");
        // Turned round half way, it goes on from where it is.
        aim.step(true, 0.25, tuning.back_s, 0.125);
        let half = aim.blend();
        aim.step(false, 0.25, tuning.back_s, dt);
        assert!(half - aim.blend() < 0.04 && aim.blend() < half);
    }

    /// Handoff W4b: at a sprint the holds give their share of the layer
    /// to the sprint's own, which is a hold of the set with a twin for a
    /// rifle with no foregrip.
    #[test]
    fn the_sprint_has_its_own_hold() {
        let motion = RifleMotion::from_repository();
        let sprint = motion.find(SPRINT_HOLD).unwrap();
        assert!(motion.get(sprint).is_hold());
        assert!(Grips::bare_of(&motion, sprint).is_some());
        let ready = holds(0.0, 0.0, 0.0).to_vec();
        assert_eq!(at_a_sprint(ready.clone(), 0.0), ready);
        assert!(at_a_sprint(Vec::new(), 1.0).is_empty(), "no rifle, no hold");
        for share in [0.25, 0.5, 1.0] {
            let mixed = at_a_sprint(ready.clone(), share);
            let all: f32 = mixed.iter().map(|(_, share)| share).sum();
            assert!((all - 1.0).abs() < 1e-6);
            assert_eq!(mixed.last(), Some(&(SPRINT_HOLD, share)));
            assert_eq!(mixed.len(), if share < 1.0 { 2 } else { 1 });
        }
        // The blend there and back is the handoff's fifth of a second.
        let sway = crate::weapon::sway::SwayTuning::from_repository();
        assert_eq!(sway.sprint_offset.blend_s, 0.2);
    }
}
