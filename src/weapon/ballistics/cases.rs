/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Spent cases (handoff W4): thrown out of the ejection port as small
//! bodies that bounce and lie where they fall. There are never more
//! than `cases.most` of them: they are kept and used again, the oldest
//! first, and each is put away after `cases.seconds`.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{Chance, Rules};
use crate::{
    inventory::{defs::ammo::Case, scene::item_scene},
    physics::GameLayer,
};

/// The scenes of a spent case, by what it is made of.
const BRASS: &str = "models/weapons/ammo_556/AMMO_556X45_CASE_SPENT_LOD1.gltf#Scene0";
const NICKEL: &str = "models/weapons/ammo_556/AMMO_556X45_CASE_SPENT_NICKEL_LOD1.gltf#Scene0";

pub fn scene(case: Case) -> &'static str {
    match case {
        Case::Brass => BRASS,
        Case::Nickel => NICKEL,
    }
}

/// A case to be thrown.
#[derive(Clone, Copy, Debug)]
pub struct Thrown {
    /// Where the ejection port is, and how the weapon is turned.
    pub at: Vec3,
    pub turned: Quat,
    /// The way out of the port, and the way the muzzle does not point.
    pub out: Vec3,
    pub back: Vec3,
    pub case: Case,
    /// How whoever holds the weapon is moving.
    pub carried: Vec3,
}

/// One of the kept cases.
#[derive(Component, Clone, Copy, Debug)]
pub struct SpentCase {
    /// Seconds it still lies; put away at nothing.
    left: f32,
    case: Case,
    /// The child that shows it.
    shown: Entity,
    /// How many times it has been thrown: it is used again.
    thrown: u32,
}

impl SpentCase {
    /// Which throw of this case is in the air or on the ground: a sound
    /// that has played for one throw plays again for the next (W7).
    pub fn thrown(&self) -> u32 {
        self.thrown
    }
}

/// The cases asked for since the last step, and the rolls of how each
/// flies.
#[derive(Resource)]
pub struct Cases {
    wanted: Vec<Thrown>,
    chance: Chance,
}

impl Default for Cases {
    fn default() -> Self {
        Self {
            wanted: Vec::new(),
            chance: Chance::new(0xca5e),
        }
    }
}

impl Cases {
    pub fn throw(&mut self, thrown: Thrown) {
        self.wanted.push(thrown);
    }
}

/// The way a case leaves, as shares of its speed along the port's out,
/// the world's up and the port's back: unit rolls scatter each.
pub fn leaving(rules: &super::CaseRules, out: Vec3, back: Vec3, rolls: [f32; 3]) -> Vec3 {
    let vary = |share: f32, roll: f32| share * (1.0 + rules.scatter * (2.0 * roll - 1.0));
    (out * vary(rules.out, rolls[0])
        + Vec3::Y * vary(rules.up, rolls[1])
        + back * vary(rules.back, rolls[2]))
        * rules.speed_ms
}

type Kept<'a> = (
    Entity,
    &'a mut SpentCase,
    &'a mut Transform,
    &'a mut Position,
    &'a mut Rotation,
    &'a mut LinearVelocity,
    &'a mut AngularVelocity,
    &'a mut Visibility,
);

/// Throws the cases asked for: a case that is put away is taken out
/// again, or a new one made while there are fewer than the most, or
/// the one that has lain longest is taken up.
fn throw(
    mut commands: Commands,
    rules: Res<Rules>,
    mut cases: ResMut<Cases>,
    mut kept: Query<Kept>,
) {
    if cases.wanted.is_empty() {
        return;
    }
    let rules = &rules.cases;
    let wanted = std::mem::take(&mut cases.wanted);
    let mut count = kept.iter().count();
    // Taken this step: not to be taken twice.
    let mut taken: Vec<Entity> = Vec::new();
    for thrown in wanted {
        let mut roll = || cases.chance.roll();
        let rolls = [roll(), roll(), roll()];
        let velocity = thrown.carried + leaving(rules, thrown.out, thrown.back, rolls);
        let spin = Vec3::new(roll() - 0.5, roll() - 0.5, roll() - 0.5) * 2.0 * rules.spin_rad_s;
        // The case lies along the bore as it leaves.
        let (at, turned) = (thrown.at, thrown.turned);
        let free = kept
            .iter()
            .filter(|(entity, ..)| !taken.contains(entity))
            .min_by(|a, b| a.1.left.total_cmp(&b.1.left))
            .map(|(entity, case, ..)| (entity, case.left));
        match free {
            Some((entity, left)) if left <= 0.0 || count >= rules.most => {
                let Ok((
                    _,
                    mut case,
                    mut placed,
                    mut position,
                    mut rotation,
                    mut linear,
                    mut angular,
                    mut shown,
                )) = kept.get_mut(entity)
                else {
                    continue;
                };
                taken.push(entity);
                case.left = rules.seconds;
                case.thrown = case.thrown.wrapping_add(1);
                *placed = Transform::from_translation(at).with_rotation(turned);
                position.0 = at;
                *rotation = Rotation::from(turned);
                linear.0 = velocity;
                angular.0 = spin;
                *shown = Visibility::Inherited;
                commands
                    .entity(entity)
                    .remove::<(RigidBodyDisabled, Sleeping)>();
                if case.case != thrown.case {
                    commands.entity(case.shown).despawn();
                    case.shown = commands
                        .spawn((look(rules, thrown.case), ChildOf(entity)))
                        .id();
                    case.case = thrown.case;
                }
            }
            _ => {
                let shown = commands.spawn(look(rules, thrown.case)).id();
                let body = commands
                    .spawn((
                        SpentCase {
                            left: rules.seconds,
                            case: thrown.case,
                            shown,
                            thrown: 1,
                        },
                        Name::new("Spent case"),
                        RigidBody::Dynamic,
                        // A cylinder's length is its +Y; a case's is its Z.
                        Collider::compound(vec![(
                            Position(Vec3::ZERO),
                            Rotation::from(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                            Collider::cylinder(rules.radius_m, rules.length_m),
                        )]),
                        Mass(rules.mass_kg),
                        Friction::new(0.7),
                        Restitution::new(0.25),
                        GameLayer::item(),
                        TransformInterpolation,
                        Transform::from_translation(at).with_rotation(turned),
                        LinearVelocity(velocity),
                        AngularVelocity(spin),
                        Visibility::Inherited,
                    ))
                    .add_child(shown)
                    .id();
                taken.push(body);
                count += 1;
            }
        }
    }
}

/// What shows a case: its scene, with its middle on the body's.
fn look(rules: &super::CaseRules, case: Case) -> impl Bundle {
    item_scene(
        scene(case),
        Transform::from_xyz(0.0, 0.0, 0.5 * rules.length_m),
    )
}

/// Puts away the cases that have lain long enough.
fn age(
    mut commands: Commands,
    time: Res<Time>,
    mut kept: Query<(Entity, &mut SpentCase, &mut Visibility)>,
) {
    for (entity, mut case, mut shown) in &mut kept {
        if case.left <= 0.0 {
            continue;
        }
        case.left -= time.delta_secs();
        if case.left <= 0.0 {
            *shown = Visibility::Hidden;
            commands.entity(entity).insert(RigidBodyDisabled);
        }
    }
}

pub(in crate::weapon) fn build(app: &mut App) {
    app.init_resource::<Cases>().add_systems(
        FixedUpdate,
        (age, throw).chain().after(super::world::BulletsFly),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A case leaves out of the port, upward and to the rear, at about
    /// the speed asked, whichever way the rifle points.
    #[test]
    fn a_case_leaves_out_up_and_back() {
        let rules = Rules::from_repository().cases;
        // A rifle pointing north (-Z): the port is on its right (+X),
        // the butt to the south.
        let mut chance = Chance::new(9);
        for _ in 0..200 {
            let rolls = [chance.roll(), chance.roll(), chance.roll()];
            let way = leaving(&rules, Vec3::X, Vec3::Z, rolls);
            assert!(way.x > 0.0 && way.y > 0.0 && way.z > 0.0, "{way}");
            let speed = way.length();
            assert!(
                speed > rules.speed_ms * 0.8 && speed < rules.speed_ms * 1.5,
                "{speed}"
            );
        }
    }
}
