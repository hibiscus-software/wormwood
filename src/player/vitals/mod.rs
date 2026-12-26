/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The player's condition and what it does to movement.
//!
//! The body's health is `character::health`'s. Here it meets the
//! controller: a hard landing hurts the legs, and whatever is wrong
//! becomes [`Limits`], multipliers on the values of `movement.ron` that
//! `locomotion::drive` applies. The controller itself knows nothing of
//! health. What is carried weighs on it the same way (`load`). A dead
//! player puts down what it carried and starts again,
//! whole, where the session began.
//!
//! The numbers are in `assets/data/vitals.ron`.

mod debug;
pub mod load;
pub mod needs;
pub mod using;

use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;
use serde::Deserialize;

use super::{
    Locomotion, Movement, Player, Posture, Stance,
    carry::{CarryRules, Carrying},
    seat::Seated,
};
use crate::{
    character::health::{Condition, Health, HealthRules, VITALS_FILE, Zone},
    core::tiered_textures::on_disk,
    inventory::{
        Definitions, Items,
        actions::{ActionId, commit},
        instance::{Holder, Location},
        storage::{Grid, Ground},
    },
    world::{map::SpawnPoint, terrain::Heightmap},
};
use load::{Ballast, Burden, LoadRules};
use needs::{Boosts, Doing, Needs, Vitals};
use using::{Effects, Using};

/// Adds the vitals debug panel (F9).
pub(super) fn panel(app: &mut App) {
    debug::build(app);
}

/// What the body's condition allows: multipliers on `movement.ron`.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// On every speed: 0 roots the body to the spot.
    pub speed: f32,
    /// On the walking and jogging speeds.
    pub walk: f32,
    /// On the sprint's speed.
    pub sprint: f32,
    /// On the jump's height.
    pub jump: f32,
    pub can_sprint: bool,
    pub can_jump: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            speed: 1.0,
            walk: 1.0,
            sprint: 1.0,
            jump: 1.0,
            can_sprint: true,
            can_jump: true,
        }
    }
}

/// What a fall does (`vitals.ron`, `fall`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fall {
    pub damage: f32,
    pub fracture_speed: f32,
    pub fracture_chance: f32,
}

/// The numbers of the player's condition (`vitals.ron`), but for health.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct VitalsRules {
    pub fall: Fall,
    pub hydration: needs::Hydration,
    pub energy: needs::Energy,
    pub stamina: needs::Stamina,
    pub load: LoadRules,
    pub carry: CarryRules,
}

impl VitalsRules {
    pub fn load() -> Self {
        let path = on_disk(VITALS_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let rules: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        let times = [
            rules.hydration.empties_in,
            rules.energy.empties_in,
            rules.stamina.sprint_empties_in,
            rules.stamina.refill_still,
            rules.stamina.refill_walking,
            rules.stamina.refill_low,
        ];
        assert!(
            times.iter().all(|time| *time > 0.0),
            "{VITALS_FILE}: every time must be above zero"
        );
        assert!(
            rules.load.free < rules.load.soft && rules.load.soft < rules.load.hard,
            "{VITALS_FILE}: the load's weights must rise"
        );
        assert!(
            rules.carry.light_kg < rules.carry.heavy_kg
                && rules.carry.heavy_kg < rules.carry.most_kg
                && rules.carry.crawl > 0.0
                && rules.carry.crawl <= rules.carry.slowest
                && (0.0..=1.0).contains(&rules.carry.slowest)
                && rules.carry.slowest > 0.0,
            "{VITALS_FILE}: carrying slows the walk between two rising weights"
        );
        rules
    }

    pub fn needs(&self) -> Needs<'_> {
        Needs {
            hydration: &self.hydration,
            energy: &self.energy,
            stamina: &self.stamina,
        }
    }

    /// The data file as it is in the repository, for tests.
    #[cfg(test)]
    pub fn from_repository() -> Self {
        Self::parse(include_str!("../../../assets/data/vitals.ron"), VITALS_FILE)
    }
}

/// Chance, for the things that are left to it: a small generator of its
/// own, so that nothing else's numbers change when a leg breaks.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Chance(u64);

impl Default for Chance {
    fn default() -> Self {
        Self(0x9e37_79b9_7f4a_7c15)
    }
}

impl Chance {
    /// From 0 up to 1.
    pub fn roll(&mut self) -> f32 {
        // xorshift64*.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40;
        bits as f32 / (1u64 << 24) as f32
    }
}

/// What a landing at `speed` does to each leg: the health it costs.
pub fn fall_damage(fall: &Fall, movement: &Movement, speed: f32) -> f32 {
    (speed - movement.air.heavy_landing).max(0.0) * fall.damage
}

/// A heavy landing hurts both legs, the more the faster the fall, and
/// may break them.
pub(super) fn land_hard(
    rules: Res<VitalsRules>,
    health_rules: Res<HealthRules>,
    movement: Res<Movement>,
    mut chance: ResMut<Chance>,
    mut player: Single<(&Locomotion, &mut Health), With<Player>>,
    mut seen: Local<f32>,
) {
    let (locomotion, health) = &mut *player;
    let Some(landed) = locomotion.landed.filter(|landed| landed.at > *seen) else {
        return;
    };
    *seen = landed.at;
    let damage = fall_damage(&rules.fall, &movement, landed.speed);
    if damage <= 0.0 {
        return;
    }
    for leg in [Zone::LeftLeg, Zone::RightLeg] {
        health.damage(&health_rules, leg, damage);
        if landed.speed > rules.fall.fracture_speed && chance.roll() < rules.fall.fracture_chance {
            health.set(leg, Condition::Fracture, true);
        }
    }
}

/// What health allows of movement.
pub fn health_limits(health: &Health, rules: &HealthRules) -> Limits {
    let broken = health.leg_broken();
    Limits {
        walk: if broken { rules.fracture_walk } else { 1.0 },
        // Pain stops a sprint, a broken leg's too; numbed, even a broken
        // leg runs.
        can_sprint: !health.in_pain(rules),
        ..default()
    }
}

/// The stance above which the body counts as crouched.
const CROUCHED: f32 = 0.5;
/// The speed above which it counts as moving, m/s.
const MOVING: f32 = 0.2;

/// What the player is doing, for its needs.
type Body<'a> = (
    &'a Locomotion,
    &'a Stance,
    &'a Posture,
    &'a LinearVelocity,
    &'a Boosts,
    &'a Burden,
    Has<Seated>,
    &'a mut Vitals,
    &'a mut Health,
);

/// What the body is doing, for a step of its needs. `jumps` are those
/// made since the last step. A `carried` body (in a vehicle's seat, or on
/// the way into or out of one) is at rest whatever its controller last
/// said and however fast it is taken along: the controller does not run
/// while it is carried, so what it last wrote is stale.
fn doing(
    locomotion: &Locomotion,
    stance: &Stance,
    posture: &Posture,
    velocity: Vec3,
    burden: &Burden,
    jumps: u32,
    carried: bool,
) -> Doing {
    let own = !carried;
    Doing {
        sprinting: own && locomotion.sprinting,
        moving: own && Vec2::new(velocity.x, velocity.z).length() > MOVING,
        low: own && (posture.low() || stance.height >= CROUCHED),
        jumps: if own { jumps } else { 0 },
        load: burden.weight,
        load_recovery: burden.recovery,
        load_sprint_drain: burden.sprint_drain,
        load_walk_drain: burden.walk_drain,
    }
}

/// Runs hydration, energy and stamina.
pub(super) fn need(
    time: Res<Time>,
    rules: Res<VitalsRules>,
    health_rules: Res<HealthRules>,
    mut player: Single<Body, With<Player>>,
    mut jumps: Local<u32>,
) {
    let (locomotion, stance, posture, velocity, boosts, burden, carried, vitals, health) =
        &mut *player;
    let doing = doing(
        locomotion,
        stance,
        posture,
        velocity.0,
        burden,
        locomotion.jumps.saturating_sub(*jumps),
        *carried,
    );
    *jumps = locomotion.jumps;
    let mut now = **vitals;
    now.step(
        rules.needs(),
        &health_rules,
        health.bypass_change_detection(),
        boosts,
        doing,
        time.delta_secs(),
    );
    if **vitals != now {
        **vitals = now;
    }
}

/// Keeps the burden that of what the player carries.
pub(super) fn weigh(
    rules: Res<VitalsRules>,
    items: Res<Items>,
    defs: Res<Definitions>,
    ballast: Res<Ballast>,
    mut player: Single<(&Holder, Ref<Boosts>, &mut Burden), With<Player>>,
) {
    let (holder, boosts, burden) = &mut *player;
    if !items.is_changed() && !boosts.is_changed() && !ballast.is_changed() {
        return;
    }
    let now = Burden::of(
        &rules.load,
        items.carried_weight(&defs, **holder) + ballast.0,
        boosts.limits,
    );
    if **burden != now {
        **burden = now;
    }
}

/// Keeps the limits those of the body's condition and its burden.
pub(super) fn limit(
    rules: Res<HealthRules>,
    vitals_rules: Res<VitalsRules>,
    mut player: Single<(&Health, &Vitals, &Burden, &Carrying, &mut Limits), With<Player>>,
) {
    let (health, vitals, burden, carrying, limits) = &mut *player;
    let mut now = health_limits(health, &rules);
    now.can_sprint &= !vitals.spent && burden.can_sprint();
    now.can_jump &= !vitals.spent && burden.can_jump();
    // Both hands full: a walk, and the slower the heavier.
    if let Some(carried) = carrying.0 {
        now.can_sprint = false;
        now.can_jump = false;
        now.walk *= vitals_rules.carry.pace(carried.weight_kg);
    }
    now.sprint *= burden.sprint;
    now.jump *= burden.jump;
    if !burden.can_move() {
        now.speed = 0.0;
    }
    if **limits != now {
        **limits = now;
    }
}

/// What of the player a death changes.
type Mortal<'a> = (
    &'a Holder,
    &'a mut Ground,
    &'a mut Health,
    &'a mut Vitals,
    &'a mut Effects,
    &'a mut Using,
    &'a mut Transform,
    &'a mut LinearVelocity,
);

/// Death: what was carried is put down where the body fell, and the
/// player starts again, whole, where the session began.
#[allow(clippy::too_many_arguments)]
pub(super) fn die(
    rules: Res<HealthRules>,
    (heightmap, spawn): (Res<Heightmap>, Res<SpawnPoint>),
    defs: Res<Definitions>,
    vitals_rules: Res<VitalsRules>,
    mut items: ResMut<Items>,
    mut player: Single<Mortal, With<Player>>,
) {
    let (holder, ground, health, vitals, effects, using, place, velocity) = &mut *player;
    if !health.dead() {
        return;
    }
    info!("player: died; starting again");
    // The pack goes down with what is in it, then what the pockets and
    // the special slots held.
    let carried: Vec<_> = items
        .iter()
        .filter(|item| match item.loc {
            Location::Worn(by)
            | Location::Hands(by)
            | Location::Slung(by, _)
            | Location::Raised(by, _) => by == **holder,
            Location::Cell(Grid::Pocket(by, _) | Grid::Special(by, _), ..) => by == **holder,
            Location::Cell(..) | Location::World | Location::Fitted { .. } => false,
        })
        .map(|item| (item.id, item.loc))
        .collect();
    for (id, loc) in carried {
        // What was in the hands is put down; the rest is dropped.
        let action = match loc {
            Location::Hands(_) => ActionId::PutDown,
            _ => ActionId::Drop,
        };
        if let Err(reject) = commit(&mut items, &defs, ground, **holder, id, action) {
            warn!("player: could not put down {id:?}: {}", reject.text());
        }
    }
    **health = Health::full(&rules);
    **vitals = Vitals::full(vitals_rules.needs());
    effects.0.clear();
    using.0 = None;
    let at = spawn.0;
    place.translation = Vec3::new(at.x, heightmap.height_at(at.x, at.y) + 0.05, at.y);
    velocity.0 = Vec3::ZERO;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fall_costs_the_legs_by_its_speed() {
        let rules = VitalsRules::from_repository();
        let movement = Movement::from_repository();
        let heavy = movement.air.heavy_landing;
        assert_eq!(fall_damage(&rules.fall, &movement, heavy - 1.0), 0.0);
        let hard = fall_damage(&rules.fall, &movement, heavy + 2.0);
        assert!((hard - 2.0 * rules.fall.damage).abs() < 1e-4);
    }

    #[test]
    fn pain_stops_the_sprint_and_a_broken_leg_slows_the_walk() {
        let rules = HealthRules::from_repository();
        let mut health = Health::full(&rules);
        assert_eq!(health_limits(&health, &rules), Limits::default());
        health.set(Zone::LeftLeg, Condition::Fracture, true);
        let limits = health_limits(&health, &rules);
        assert!(!limits.can_sprint);
        assert_eq!(limits.walk, rules.fracture_walk);
        health.numbed = true;
        let limits = health_limits(&health, &rules);
        assert!(limits.can_sprint, "painkillers lift the block");
        assert_eq!(limits.walk, rules.fracture_walk);
    }

    /// Handoff V6b, step 0: a body in a seat spends nothing, whatever the
    /// controller last said of it and however fast the vehicle goes. The
    /// seat does not matter (driver and passenger are carried alike), and
    /// out of it the next step is the body's own again.
    #[test]
    fn a_carried_body_is_at_rest() {
        let rules = VitalsRules::from_repository();
        let health_rules = HealthRules::from_repository();
        // As the controller left it: in a sprint, crouched and overloaded,
        // and now going at the jeep's 80 km/h.
        let mut locomotion = Locomotion::default();
        locomotion.sprinting = true;
        let mut stance = Stance::default();
        stance.height = 1.0;
        let burden = Burden::of(&rules.load, rules.load.soft + 5.0, 0.0);
        let speed = Vec3::new(0.0, 0.0, -80.0 / 3.6);
        let now = |carried: bool| {
            doing(
                &locomotion,
                &stance,
                &Posture::default(),
                speed,
                &burden,
                1,
                carried,
            )
        };
        let seated = now(true);
        assert!(!seated.sprinting && !seated.moving && !seated.low);
        assert_eq!(seated.jumps, 0);

        // Five minutes of it against five minutes standing still.
        let run = |doing: Doing, from: f32| {
            let mut health = Health::full(&health_rules);
            let mut vitals = Vitals::full(rules.needs());
            vitals.stamina = from;
            for _ in 0..3000 {
                let boosts = Boosts::default();
                vitals.step(
                    rules.needs(),
                    &health_rules,
                    &mut health,
                    &boosts,
                    doing,
                    0.1,
                );
            }
            vitals
        };
        let still = Doing {
            load: burden.weight,
            load_recovery: burden.recovery,
            load_sprint_drain: burden.sprint_drain,
            load_walk_drain: burden.walk_drain,
            ..default()
        };
        let most = rules.stamina.most;
        assert_eq!(run(seated, most).stamina, most, "no stamina is lost");
        assert_eq!(run(seated, most), run(still, most), "the resting rates");
        assert_eq!(run(seated, 10.0), run(still, 10.0), "and it comes back");

        // Out of the seat the same body is sprinting again.
        let afoot = now(false);
        assert!(afoot.sprinting && afoot.moving && afoot.low);
        assert_eq!(afoot.jumps, 1);
        assert!(run(afoot, most).stamina < most);
    }

    #[test]
    fn chance_rolls_between_nought_and_one() {
        let mut chance = Chance::default();
        let rolls: Vec<f32> = (0..1000).map(|_| chance.roll()).collect();
        assert!(rolls.iter().all(|roll| (0.0..1.0).contains(roll)));
        let mean = rolls.iter().sum::<f32>() / 1000.0;
        assert!((mean - 0.5).abs() < 0.05, "{mean}");
    }
}
