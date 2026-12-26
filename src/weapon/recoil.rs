/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Recoil (handoff W5). A shot's impulse is worked out from the round,
//! the barrel and the fitted parts ([`impulse`]); divided by the weight
//! of the weapon as it is built and loaded it is the kick speed, and the
//! kick speed becomes three motions of the held rifle ([`Recoil`]): back
//! along the bore, the muzzle's rise, and a turn to one side. Each is a
//! critically damped spring that is stepped in closed form, so nothing
//! here depends on the frame rate.
//!
//! The rise and the turn are split. A share (`recovers`) is the
//! spring's: the rifle comes back to where it pointed by itself. The
//! rest is owed to the look of whoever holds the weapon and is paid
//! into it over a few hundredths of a second ([`Recoil::advance`]), so
//! a burst climbs unless it is pulled down. The camera has a short kick
//! and a roll of its own, which move no bullet.
//!
//! There is no hidden spread: the bullet leaves along the bore as the
//! kicked rifle has it (`weapon::fire`), since the rifle is placed with
//! the kick on it (`weapon::held`).
//!
//! The values are data (`assets/data/weapon_recoil.ron`), keyed by item
//! id where they are a part's or a load's.

use std::collections::HashMap;

use bevy::prelude::*;
use serde::Deserialize;

use super::{Corrections, fire::ShotFired, held::HeldRifle};
use crate::{
    core::tiered_textures::on_disk,
    inventory::{Definitions, Items, defs::DefId, fitting, instance::ItemId},
};

const RECOIL_FILE: &str = "data/weapon_recoil.ron";

/// A spring is back within a twentieth of its peak this many of its
/// own time constants after a kick from rest (`e * x * exp(-x) = 0.05`).
const SETTLED: f32 = 5.7439;

fn one() -> f32 {
    1.0
}

/// What a load adds (`loads`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadRecoil {
    /// The powder, grams.
    pub powder_g: f32,
}

/// What a fitted part does (`parts`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartRecoil {
    /// Multiplies the shot's impulse.
    #[serde(default = "one")]
    pub impulse: f32,
    /// Multiplies the rise and the turn.
    #[serde(default = "one")]
    pub climb: f32,
    /// It is a stock.
    #[serde(default)]
    pub stock: bool,
    /// The state of it that, off its rest value, folds the stock away.
    #[serde(default)]
    pub folds: Option<String>,
}

/// The rise and the turn by how the weapon is held (`hold`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoldFactors {
    pub left_hand_off: f32,
    pub crouched: f32,
    pub prone: f32,
    pub moving: f32,
    pub not_aiming: f32,
}

/// How a weapon is held as a shot leaves it, by whoever owns the
/// character.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    /// The crouch height, 0 standing to 1 the lowest crouch, and how far
    /// down the body is lying, 0 to 1.
    pub crouch: f32,
    pub prone: f32,
    /// The body is moving over the ground.
    pub moving: bool,
    /// The share of the way to the eye the weapon is.
    pub aim: f32,
    /// The left hand is on the rifle.
    pub left_on: bool,
}

impl Default for Hold {
    /// Standing still, aimed, both hands on.
    fn default() -> Self {
        Self {
            crouch: 0.0,
            prone: 0.0,
            moving: false,
            aim: 1.0,
            left_on: true,
        }
    }
}

impl HoldFactors {
    /// What a hold multiplies the rise and the turn by.
    pub fn of(&self, hold: &Hold) -> f32 {
        let mix = |from: f32, to: f32, share: f32| from + (to - from) * share.clamp(0.0, 1.0);
        let stance = mix(mix(1.0, self.crouched, hold.crouch), self.prone, hold.prone);
        stance
            * if hold.moving { self.moving } else { 1.0 }
            * mix(self.not_aiming, 1.0, hold.aim)
            * if hold.left_on {
                1.0
            } else {
                self.left_hand_off
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackTuning {
    /// Metres for each metre a second of kick.
    pub m_per_ms: f32,
    pub return_s: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RiseTuning {
    /// Degrees for each metre a second of kick.
    pub deg_per_ms: f32,
    /// The turn to one side, as a share of the rise.
    pub turn_share: f32,
    pub rise_spread: f32,
    pub turn_spread: f32,
    /// How much oftener the turn is to the right: 0 evenly, 1 always.
    pub turn_bias: f32,
    /// The share the rifle comes back from by itself, and in how long.
    pub recovers: f32,
    pub recover_s: f32,
    /// Seconds over which the rest goes into the look.
    pub climb_s: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BurstTuning {
    pub first_shots: u32,
    pub settle_shots: u32,
    pub sustained: f32,
    pub gap_s: f32,
}

impl BurstTuning {
    /// What the climb of the shot after `before` others of a burst is
    /// multiplied by.
    pub fn factor(&self, before: u32) -> f32 {
        if before < self.first_shots {
            return 1.0;
        }
        let past = (before - self.first_shots + 1) as f32;
        let share = (past / self.settle_shots.max(1) as f32).min(1.0);
        1.0 + (self.sustained - 1.0) * share
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewTuning {
    /// The camera's kick, as a share of the rifle's rise.
    pub share: f32,
    /// Its roll, degrees, at a kick of `roll_at_ms`.
    pub roll_deg: f32,
    pub roll_at_ms: f32,
    pub return_s: f32,
}

/// `weapon_recoil.ron`.
#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoilTuning {
    pub gas_speed_ms: f32,
    pub loads: HashMap<String, LoadRecoil>,
    pub parts: HashMap<String, PartRecoil>,
    pub stock_folded: f32,
    pub no_stock: f32,
    pub hold: HoldFactors,
    pub back: BackTuning,
    pub rise: RiseTuning,
    pub burst: BurstTuning,
    pub view: ViewTuning,
}

impl RecoilTuning {
    pub fn load() -> Self {
        let path = on_disk(RECOIL_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        assert!(
            tuning.back.return_s > 0.0
                && tuning.rise.recover_s > 0.0
                && tuning.rise.climb_s > 0.0
                && tuning.view.return_s > 0.0
                && tuning.view.roll_at_ms > 0.0,
            "{RECOIL_FILE}: every time is above zero"
        );
        assert!(
            (0.0..=1.0).contains(&tuning.rise.recovers)
                && (0.0..=1.0).contains(&tuning.rise.turn_bias)
                && (0.0..1.0).contains(&tuning.rise.rise_spread)
                && (0.0..=1.0).contains(&tuning.rise.turn_spread),
            "{RECOIL_FILE}: recovers, turn_bias and the spreads are shares"
        );
        tuning
    }

    /// Complains of every id that names no item, once, as the game
    /// starts: a part renamed in `weapons.ron` would otherwise silently
    /// stop counting.
    pub fn check(&self, defs: &Definitions) {
        for id in self.loads.keys().chain(self.parts.keys()) {
            assert!(
                defs.find(id).is_some(),
                "{RECOIL_FILE}: no item {id} in the item data"
            );
        }
    }
}

#[cfg(test)]
impl RecoilTuning {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(
            include_str!("../../assets/data/weapon_recoil.ron"),
            RECOIL_FILE,
        )
    }
}

/// What a weapon as it is put together does to a shot's kick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Built {
    /// The impulse factors of its parts, multiplied.
    pub impulse: f32,
    /// The climb factors of its parts and of its stock, multiplied.
    pub climb: f32,
    /// Its weight with the magazine and its rounds, kilograms.
    pub weight_kg: f32,
}

/// The figures of a weapon as it is built and loaded.
pub fn built(items: &Items, defs: &Definitions, tuning: &RecoilTuning, weapon: ItemId) -> Built {
    let (mut impulse, mut climb) = (1.0, 1.0);
    let (mut stock, mut folded) = (false, false);
    for part in fitting::parts(items, defs, weapon) {
        let Some(item) = items.get(part) else {
            continue;
        };
        let def = defs.get(item.def);
        let Some(of) = tuning.parts.get(def.id.as_str()) else {
            continue;
        };
        impulse *= of.impulse;
        climb *= of.climb;
        stock |= of.stock;
        folded |= of
            .folds
            .as_deref()
            .and_then(|state| def.state(state))
            .and_then(|state| item.states.get(usize::from(state)))
            .is_some_and(|value| *value != 0);
    }
    climb *= match (stock, folded) {
        (false, _) => tuning.no_stock,
        (true, true) => tuning.stock_folded,
        (true, false) => 1.0,
    };
    Built {
        impulse,
        climb,
        weight_kg: fitting::weight(items, defs, weapon),
    }
}

/// The impulse of a shot of `load` from a barrel that gives
/// `velocity_factor` of its listed speed, through parts that pass
/// `factor` of it: newton seconds. Nothing for what is not a round.
pub fn impulse(
    tuning: &RecoilTuning,
    defs: &Definitions,
    load: DefId,
    velocity_factor: f32,
    factor: f32,
) -> Option<f32> {
    let def = defs.get(load);
    let ammo = def.ammo.as_ref()?;
    let powder = tuning
        .loads
        .get(def.id.as_str())
        .map_or(0.0, |load| load.powder_g);
    let bullet = ammo.mass_g * 1e-3 * ammo.velocity_ms * velocity_factor;
    Some((bullet + powder * 1e-3 * tuning.gas_speed_ms) * factor)
}

/// The speed a weapon of this weight comes back at, metres a second.
pub fn kick_speed(impulse: f32, weight_kg: f32) -> f32 {
    impulse / weight_kg.max(0.1)
}

/// The rise and the turn of one shot from a build, aimed and standing
/// still with both hands on, with nothing random in them: degrees. For
/// the Modding window's readout.
pub fn per_shot(tuning: &RecoilTuning, kick_ms: f32, built: &Built) -> (f32, f32) {
    let rise = tuning.rise.deg_per_ms * kick_ms * built.climb;
    (rise, rise * tuning.rise.turn_share)
}

/// The rise and the turn of one shot of a weapon's reference load from
/// it as it is built ([`per_shot`]): degrees. Nothing for what has no
/// barrel or no reference load.
pub fn readout(
    tuning: &RecoilTuning,
    items: &Items,
    defs: &Definitions,
    root: ItemId,
) -> Option<(f32, f32)> {
    let figures = fitting::figures(items, defs, root);
    figures.accuracy_moa?;
    let load = items
        .get(root)
        .and_then(|item| defs.get(item.def).weapon.as_ref())
        .and_then(|weapon| weapon.reference_load.as_deref())
        .and_then(|id| defs.find(id))?;
    let built = built(items, defs, tuning, root);
    let impulse = impulse(tuning, defs, load, figures.velocity_factor, built.impulse)?;
    Some(per_shot(
        tuning,
        kick_speed(impulse, built.weight_kg),
        &built,
    ))
}

/// A critically damped spring: where it is and how fast it moves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spring {
    x: f32,
    v: f32,
}

impl Spring {
    /// The rate of a spring that is back in `return_s`.
    fn rate(return_s: f32) -> f32 {
        SETTLED / return_s.max(1e-3)
    }

    /// Moves it on by `dt` seconds, exactly.
    fn step(&mut self, rate: f32, dt: f32) {
        let fall = (-rate * dt).exp();
        let a = self.v + rate * self.x;
        (self.x, self.v) = ((self.x + a * dt) * fall, (self.v - a * rate * dt) * fall);
    }

    /// Kicks it so that from rest it would go out as far as `peak`.
    fn kick(&mut self, rate: f32, peak: f32) {
        self.v += peak * rate * std::f32::consts::E;
    }

    fn still(&self) -> bool {
        self.x.abs() < 1e-6 && self.v.abs() < 1e-5
    }
}

/// One shot as the recoil is told of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// Newton seconds, and the speed the weapon comes back at.
    pub impulse: f32,
    pub kick_ms: f32,
    /// What the build and the hold multiply the rise and the turn by.
    pub climb: f32,
}

/// What the last shot came to: for the Weapon tab.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LastShot {
    pub impulse: f32,
    pub kick_ms: f32,
    /// Degrees up, and to the right.
    pub rise: f32,
    pub turn: f32,
}

/// Where the kick has a held rifle: metres back along its bore, and
/// degrees its muzzle is up and to the right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Offset {
    pub back: f32,
    pub rise: f32,
    pub turn: f32,
}

/// The recoil of one weapon instance, between shots.
#[derive(Clone, Debug, PartialEq)]
pub struct Recoil {
    /// The generator of what is random, seeded by the instance so that
    /// a burst can be repeated.
    seed: u64,
    back: Spring,
    rise: Spring,
    turn: Spring,
    view: Spring,
    roll: Spring,
    /// Degrees up and to the right still owed to the look.
    owed: Vec2,
    /// The shots of the burst so far, and the seconds since the last.
    run: u32,
    since: f32,
    pub last: LastShot,
    /// What the burst has put, or will put, into the look: degrees up
    /// and to the right.
    pub climbed: Vec2,
}

impl Recoil {
    pub fn new(seed: u64) -> Self {
        Self {
            // Never zero, and well mixed for neighbouring ids.
            seed: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            back: Spring::default(),
            rise: Spring::default(),
            turn: Spring::default(),
            view: Spring::default(),
            roll: Spring::default(),
            owed: Vec2::ZERO,
            run: 0,
            since: f32::MAX,
            last: LastShot::default(),
            climbed: Vec2::ZERO,
        }
    }

    /// The next number of the instance's own sequence, 0 to 1.
    fn roll(&mut self) -> f32 {
        // SplitMix64.
        self.seed = self.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A shot leaves.
    pub fn shot(&mut self, tuning: &RecoilTuning, shot: Shot) {
        if self.since > tuning.burst.gap_s {
            self.run = 0;
            self.climbed = Vec2::ZERO;
        }
        let sustain = tuning.burst.factor(self.run);
        self.run += 1;
        self.since = 0.0;
        let of = &tuning.rise;
        let (a, b, c) = (self.roll(), self.roll(), self.roll());
        let base = of.deg_per_ms * shot.kick_ms * shot.climb * sustain;
        let rise = base * (1.0 + of.rise_spread * (2.0 * a - 1.0));
        let side = if b < 0.5 + 0.5 * of.turn_bias {
            1.0
        } else {
            -1.0
        };
        let turn = side * base * of.turn_share * (1.0 + of.turn_spread * (2.0 * c - 1.0));
        let rate = Spring::rate(of.recover_s);
        self.rise.kick(rate, rise * of.recovers);
        self.turn.kick(rate, turn * of.recovers);
        let stays = Vec2::new(rise, turn) * (1.0 - of.recovers);
        self.owed += stays;
        self.climbed += stays;
        self.back.kick(
            Spring::rate(tuning.back.return_s),
            tuning.back.m_per_ms * shot.kick_ms,
        );
        let view = Spring::rate(tuning.view.return_s);
        self.view.kick(view, rise * tuning.view.share);
        self.roll.kick(
            view,
            side * tuning.view.roll_deg * shot.kick_ms / tuning.view.roll_at_ms,
        );
        self.last = LastShot {
            impulse: shot.impulse,
            kick_ms: shot.kick_ms,
            rise,
            turn,
        };
    }

    /// Moves it on by `dt` seconds and says what goes into the look
    /// meanwhile: degrees up and to the right.
    pub fn advance(&mut self, tuning: &RecoilTuning, dt: f32) -> Vec2 {
        if dt <= 0.0 {
            return Vec2::ZERO;
        }
        self.since = (self.since + dt).min(f32::MAX);
        let rate = Spring::rate(tuning.rise.recover_s);
        self.rise.step(rate, dt);
        self.turn.step(rate, dt);
        self.back.step(Spring::rate(tuning.back.return_s), dt);
        let view = Spring::rate(tuning.view.return_s);
        self.view.step(view, dt);
        self.roll.step(view, dt);
        let paid = self.owed * (1.0 - (-dt / tuning.rise.climb_s).exp());
        self.owed -= paid;
        if self.owed.length_squared() < 1e-12 {
            self.owed = Vec2::ZERO;
        }
        paid
    }

    /// Where it has the rifle.
    pub fn offset(&self) -> Offset {
        Offset {
            back: self.back.x,
            rise: self.rise.x,
            turn: self.turn.x,
        }
    }

    /// The camera's own kick: degrees up, and rolled to the right.
    pub fn view(&self) -> (f32, f32) {
        (self.view.x, self.roll.x)
    }

    /// What the last shot came to.
    pub fn last(&self) -> LastShot {
        self.last
    }

    /// Nothing of it moves any more.
    pub fn still(&self) -> bool {
        [self.back, self.rise, self.turn, self.view, self.roll]
            .iter()
            .all(Spring::still)
            && self.owed == Vec2::ZERO
    }
}

/// A rifle `back` metres back along its bore, its muzzle `rise` up and
/// `turn` to the right, radians, about `about` (in its own space: the
/// butt, where the shoulder holds it).
pub fn kicked(at: Transform, about: Vec3, back: f32, rise: f32, turn: f32) -> Transform {
    if back == 0.0 && rise == 0.0 && turn == 0.0 {
        return at;
    }
    // About its own X a turn above zero lifts the muzzle (-Z); about
    // its own Y one above zero takes it to the left.
    let turned = Quat::from_rotation_y(-turn) * Quat::from_rotation_x(rise);
    at * Transform {
        translation: about - turned * about + Vec3::Z * back,
        rotation: turned,
        scale: Vec3::ONE,
    }
}

/// On a held rifle: where the recoil has it, in its own space
/// (`held::place` puts it there).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Kick {
    /// Metres back, and radians up and to the right.
    pub back: f32,
    pub rise: f32,
    pub turn: f32,
}

/// On a character with a weapon in its hands: what the recoil asks of
/// whoever owns it this frame.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Kicked {
    /// What goes into the look this frame: radians up and to the right.
    pub look: Vec2,
    /// The camera's own kick: radians up, and rolled to the right.
    pub view: f32,
    pub roll: f32,
}

/// The recoil of every weapon that has fired.
#[derive(Resource, Default, Debug)]
pub struct Recoils(HashMap<ItemId, Recoil>);

impl Recoils {
    pub fn get(&self, weapon: ItemId) -> Option<&Recoil> {
        self.0.get(&weapon)
    }
}

/// When the recoil is worked out for the frame.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RecoilSystems;

/// Takes the shots of the step into the recoil of their weapons.
fn kick(
    (tuning, defs, items): (Res<RecoilTuning>, Res<Definitions>, Res<Items>),
    corrections: Res<Corrections>,
    mut shots: MessageReader<ShotFired>,
    mut recoils: ResMut<Recoils>,
    rifles: Query<&HeldRifle>,
    holds: Query<&Hold>,
) {
    for shot in shots.read() {
        if !corrections.recoil {
            continue;
        }
        let built = built(&items, &defs, &tuning, shot.weapon);
        let figures = fitting::figures(&items, &defs, shot.weapon);
        let Some(impulse) = impulse(
            &tuning,
            &defs,
            shot.load,
            figures.velocity_factor,
            built.impulse,
        ) else {
            continue;
        };
        let hold = rifles
            .iter()
            .find(|held| held.weapon.is_some_and(|(id, _)| id == shot.weapon))
            .and_then(|held| holds.get(held.holder).ok())
            .copied()
            .unwrap_or_default();
        recoils
            .0
            .entry(shot.weapon)
            .or_insert_with(|| Recoil::new(u64::from(shot.weapon.0)))
            .shot(
                &tuning,
                Shot {
                    impulse,
                    kick_ms: kick_speed(impulse, built.weight_kg),
                    climb: built.climb * tuning.hold.of(&hold),
                },
            );
    }
}

type Kickable<'a> = (Entity, &'a HeldRifle, Option<&'a Kick>);

/// Moves every recoil on, puts each rifle's kick on it and tells its
/// holder what the look and the camera are to do.
fn advance(
    mut commands: Commands,
    time: Res<Time>,
    (tuning, items): (Res<RecoilTuning>, Res<Items>),
    mut recoils: ResMut<Recoils>,
    rifles: Query<Kickable>,
    kicked: Query<(Entity, &Kicked)>,
) {
    if recoils.0.is_empty() {
        return;
    }
    let dt = time.delta_secs();
    let mut told: Vec<(Entity, Kicked)> = Vec::new();
    for (weapon, recoil) in recoils.0.iter_mut() {
        let look = recoil.advance(&tuning, dt);
        let rifle = rifles
            .iter()
            .find(|(_, held, _)| held.weapon.is_some_and(|(id, _)| id == *weapon));
        let Some((rifle, held, was)) = rifle else {
            continue;
        };
        let offset = recoil.offset();
        let next = Kick {
            back: offset.back,
            rise: offset.rise.to_radians(),
            turn: offset.turn.to_radians(),
        };
        if was != Some(&next) {
            commands.entity(rifle).insert(next);
        }
        let (view, roll) = recoil.view();
        told.push((
            held.holder,
            Kicked {
                look: Vec2::new(look.x.to_radians(), look.y.to_radians()),
                view: view.to_radians(),
                roll: roll.to_radians(),
            },
        ));
    }
    // A weapon that is at rest, or gone, has no recoil to keep.
    recoils
        .0
        .retain(|weapon, recoil| !recoil.still() && items.get(*weapon).is_some());
    for (holder, was) in &kicked {
        match told.iter().find(|(of, _)| *of == holder) {
            Some((_, next)) if next == was => {}
            Some((_, next)) => {
                commands.entity(holder).insert(*next);
            }
            None => {
                commands.entity(holder).remove::<Kicked>();
            }
        }
    }
    for (holder, next) in told {
        if kicked.get(holder).is_err() {
            commands.entity(holder).insert(next);
        }
    }
}

/// The ids in the data are checked against the items once both are
/// there.
fn check_data(tuning: Res<RecoilTuning>, defs: Res<Definitions>) {
    tuning.check(&defs);
}

pub(super) fn build(app: &mut App) {
    app.insert_resource(RecoilTuning::load())
        .init_resource::<Recoils>()
        .add_systems(Startup, check_data)
        .add_systems(Update, (kick, advance).chain().in_set(RecoilSystems));
}

/// As `held::check_systems`.
#[cfg(test)]
pub fn check_systems(world: &mut World) {
    use bevy::ecs::system::IntoSystem;
    IntoSystem::into_system(kick).initialize(world);
    IntoSystem::into_system(advance).initialize(world);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{
        fitting::{Builds, assemble},
        instance::Location,
    };

    struct Bench {
        tuning: RecoilTuning,
        defs: Definitions,
        builds: Builds,
        items: Items,
    }

    impl Bench {
        fn new() -> Self {
            let defs = Definitions::from_repository();
            Self {
                tuning: RecoilTuning::from_repository(),
                builds: Builds::from_repository(&defs),
                defs,
                items: Items::default(),
            }
        }

        /// A build by name, with `rounds` of M855 in its magazine.
        fn rifle(&mut self, build: &str, rounds: u16) -> ItemId {
            let build = self
                .builds
                .0
                .iter()
                .find(|of| of.name == build)
                .unwrap_or_else(|| panic!("no build {build}"));
            let rifle = assemble(&mut self.items, &self.defs, build, Location::World);
            let ball = self.ball();
            if let Some(magazine) = crate::weapon::fire::magazine(&self.items, &self.defs, rifle) {
                self.items.fill_magazine(magazine, ball, rounds);
            }
            rifle
        }

        fn ball(&self) -> DefId {
            self.defs.find("AMMO_556X45_M855").unwrap()
        }

        fn part(&self, rifle: ItemId, id: &str) -> ItemId {
            let def = self.defs.find(id).unwrap();
            fitting::parts(&self.items, &self.defs, rifle)
                .into_iter()
                .find(|part| self.items.get(*part).unwrap().def == def)
                .unwrap_or_else(|| panic!("no {id} on it"))
        }

        /// The impulse, the kick speed and the climb factor of a shot of
        /// M855 from a weapon.
        fn shot(&self, rifle: ItemId) -> Shot {
            let built = built(&self.items, &self.defs, &self.tuning, rifle);
            let figures = fitting::figures(&self.items, &self.defs, rifle);
            let impulse = impulse(
                &self.tuning,
                &self.defs,
                self.ball(),
                figures.velocity_factor,
                built.impulse,
            )
            .unwrap();
            Shot {
                impulse,
                kick_ms: kick_speed(impulse, built.weight_kg),
                climb: built.climb,
            }
        }
    }

    /// The data names items that exist, and every load has its powder.
    #[test]
    fn the_data_names_real_items() {
        let bench = Bench::new();
        bench.tuning.check(&bench.defs);
        let loads = bench
            .defs
            .iter()
            .filter(|(_, def)| def.ammo.is_some())
            .count();
        assert_eq!(bench.tuning.loads.len(), loads);
        assert_eq!(bench.tuning.loads["AMMO_556X45_M193"].powder_g, 1.60);
    }

    /// The default build with M855: the bullet's 4.02 g at 848 m/s and
    /// 1.65 g of powder at 1,200, through the compensator; over the
    /// weight of the rifle with thirty rounds in it.
    #[test]
    fn the_default_build_kicks_as_the_arithmetic_says() {
        let mut bench = Bench::new();
        let rifle = bench.rifle("BRN-180 default", 30);
        let built = built(&bench.items, &bench.defs, &bench.tuning, rifle);
        let shot = bench.shot(rifle);
        let bare: f32 = (4.02e-3 * 948.0 * 0.895) + 1.65e-3 * 1200.0;
        println!(
            "default build, M855: {:.3} N s bare, x{:.2} = {:.3} N s; {:.3} kg; {:.3} m/s; \
             climb x{:.3}",
            bare, built.impulse, shot.impulse, built.weight_kg, shot.kick_ms, built.climb
        );
        assert!((bare - 5.39).abs() < 0.02, "{bare}");
        assert!((shot.impulse - bare * built.impulse).abs() < 1e-4);
        assert!((shot.kick_ms - shot.impulse / built.weight_kg).abs() < 1e-5);
        // The handoff's "about 5.4 N s and 1.5 m/s" is the bare figure
        // over the loaded rifle.
        let handoff = bare / built.weight_kg;
        assert!((handoff - 1.5).abs() < 0.1, "{handoff}");
        let (rise, turn) = per_shot(&bench.tuning, shot.kick_ms, &built);
        println!("per shot, aimed and standing: rise {rise:.2} deg, turn {turn:.2} deg");
        assert!((turn - rise * 0.25).abs() < 1e-6);
        // The Modding window reads the same off it with its reference
        // load, and nothing off a part.
        let read = readout(&bench.tuning, &bench.items, &bench.defs, rifle).unwrap();
        println!("the Modding window reads {:.1} / {:.1} deg", read.0, read.1);
        assert!((read.0 - rise).abs() < rise * 0.1 && (read.1 - read.0 * 0.25).abs() < 1e-6);
        let part = fitting::parts(&bench.items, &bench.defs, rifle)
            .into_iter()
            .find(|part| *part != rifle)
            .unwrap();
        assert_eq!(
            readout(&bench.tuning, &bench.items, &bench.defs, part),
            None
        );
    }

    /// A heavier build, a suppressor and a foregrip each kick less; a
    /// folded stock, and no stock at all, more; an emptying magazine a
    /// very little more.
    #[test]
    fn the_parts_change_the_kick() {
        let mut bench = Bench::new();
        let rifle = bench.rifle("BRN-180 default", 30);
        let base = bench.shot(rifle);
        let rise = |shot: Shot| shot.kick_ms * shot.climb;

        // The full build: the suppressor's weight and its share of the
        // blast, and the foregrip.
        let full = bench.rifle("BRN-180 full", 30);
        let all = bench.shot(full);
        assert!(all.impulse < base.impulse && all.kick_ms < base.kick_ms);
        assert!(rise(all) < rise(base));
        let ratio = all.impulse / base.impulse;
        assert!((ratio - 0.75 / 0.90).abs() < 1e-3, "{ratio}");

        // Without the suppressor the full build still has the foregrip.
        let suppressor = bench.part(full, "MOD_SUPP_OCL_POLONIUM");
        fitting::remove(&mut bench.items, suppressor).unwrap();
        let gripped = bench.shot(full);
        assert!(gripped.impulse > all.impulse && gripped.kick_ms > all.kick_ms);
        assert!((gripped.climb / base.climb - 0.88).abs() < 1e-4);
        assert!(rise(gripped) < rise(base));
        // Without the foregrip it is the default build.
        let foregrip = bench.part(full, "MOD_FGRIP_BCM_MOD_3_MLOK_BLK");
        fitting::remove(&mut bench.items, foregrip).unwrap();
        let plain = bench.shot(full);
        assert!((rise(plain) - rise(base)).abs() < 1e-4);

        // A heavier build of the same parts: weight alone.
        let heavy = Shot {
            kick_ms: kick_speed(base.impulse, 4.5),
            ..base
        };
        assert!(heavy.kick_ms < base.kick_ms);

        // The stock folded.
        assert!(fitting::preset(
            &mut bench.items,
            &bench.defs,
            rifle,
            "hinge",
            1
        ));
        let folded = bench.shot(rifle);
        assert!((folded.climb / base.climb - 1.6).abs() < 1e-4);
        assert!(fitting::preset(
            &mut bench.items,
            &bench.defs,
            rifle,
            "hinge",
            0
        ));
        // The butt pad off, then the stock off.
        let pad = bench.part(rifle, "MOD_BUTTPAD_MAGPUL_CTR");
        fitting::remove(&mut bench.items, pad).unwrap();
        let bare_stock = bench.shot(rifle);
        assert!((bare_stock.climb * 0.95 - base.climb).abs() < 1e-4);
        let stock = bench.part(rifle, "MOD_STOCK_MAGPUL_CTR");
        fitting::remove(&mut bench.items, stock).unwrap();
        let none = bench.shot(rifle);
        assert!((none.climb - 2.2).abs() < 1e-4, "{}", none.climb);

        // The last round against the first: lighter, so a little more.
        let mut bench = Bench::new();
        let (full, last) = (
            bench.rifle("BRN-180 default", 30),
            bench.rifle("BRN-180 default", 1),
        );
        let (full, last) = (bench.shot(full), bench.shot(last));
        let more = last.kick_ms / full.kick_ms;
        assert!(more > 1.05 && more < 1.15, "{more}");
    }

    /// The hold: each of the handoff's factors alone, and together.
    #[test]
    fn the_hold_changes_the_climb() {
        let hold = RecoilTuning::from_repository().hold;
        let aimed = Hold::default();
        assert_eq!(hold.of(&aimed), 1.0);
        let of = |change: fn(&mut Hold)| {
            let mut next = aimed;
            change(&mut next);
            hold.of(&next)
        };
        assert_eq!(of(|hold| hold.crouch = 1.0), 0.85);
        assert_eq!(of(|hold| hold.prone = 1.0), 0.6);
        assert_eq!(of(|hold| hold.moving = true), 1.15);
        assert_eq!(of(|hold| hold.aim = 0.0), 1.25);
        assert_eq!(of(|hold| hold.left_on = false), 1.8);
        // Lying down the crouch counts for nothing.
        let lying = Hold {
            crouch: 1.0,
            prone: 1.0,
            ..aimed
        };
        assert_eq!(hold.of(&lying), 0.6);
        let worst = Hold {
            moving: true,
            aim: 0.0,
            left_on: false,
            ..aimed
        };
        assert!((hold.of(&worst) - 1.15 * 1.25 * 1.8).abs() < 1e-5);
    }

    /// One shot, with all of the rise the spring's: the rifle goes up
    /// by the rise the data gives and is back within 0.1 degrees of
    /// where it pointed 0.3 s later, nothing is owed to the look, and
    /// it is back along the bore in 0.12 s.
    #[test]
    fn one_shot_comes_back() {
        let mut bench = Bench::new();
        let rifle = bench.rifle("BRN-180 default", 30);
        let shot = bench.shot(rifle);
        bench.tuning.rise.recovers = 1.0;
        let tuning = &bench.tuning;
        for hz in [30.0_f32, 60.0, 144.0, 1000.0] {
            let mut recoil = Recoil::new(7);
            recoil.shot(tuning, shot);
            let wanted = recoil.last.rise;
            let nominal = tuning.rise.deg_per_ms * shot.kick_ms * shot.climb;
            assert!((wanted / nominal - 1.0).abs() <= tuning.rise.rise_spread + 1e-5);
            let (mut peak, mut back_peak, mut look) = (0.0_f32, 0.0_f32, Vec2::ZERO);
            let (mut at_03, mut back_012) = (None, None);
            let frames = (0.6 * hz) as usize;
            for frame in 1..=frames {
                look += recoil.advance(tuning, 1.0 / hz);
                let now = frame as f32 / hz;
                let offset = recoil.offset();
                peak = peak.max(offset.rise);
                back_peak = back_peak.max(offset.back);
                if now >= 0.3 && at_03.is_none() {
                    at_03 = Some(offset.rise.hypot(offset.turn));
                }
                if now >= 0.12 && back_012.is_none() {
                    back_012 = Some(offset.back);
                }
            }
            assert_eq!(look, Vec2::ZERO);
            let at_03 = at_03.unwrap();
            assert!(at_03 < 0.1, "{hz}: {at_03} deg off after 0.3 s");
            // Sampled finely the peak is what the data says.
            if hz >= 1000.0 {
                assert!((peak / wanted - 1.0).abs() < 0.01, "{peak} of {wanted}");
                let most = tuning.back.m_per_ms * shot.kick_ms;
                assert!((back_peak / most - 1.0).abs() < 0.01);
                println!(
                    "one shot: rise {wanted:.2} deg, {at_03:.3} deg left at 0.3 s; back \
                     {:.1} mm",
                    most * 1000.0
                );
            }
            assert!(back_012.unwrap() < 0.06 * tuning.back.m_per_ms * shot.kick_ms);
            assert!(recoil.offset().rise.abs() < 1e-3);
        }
    }

    /// A burst of thirty with nobody pulling down: where the muzzle
    /// points when the last shot leaves and where the look ends up.
    fn burst(tuning: &RecoilTuning, shot: Shot, seed: u64, hz: f32) -> (Vec<Vec2>, Vec2) {
        let every = 60.0 / 700.0;
        let dt = 1.0 / hz;
        let mut recoil = Recoil::new(seed);
        let (mut look, mut now, mut fired) = (Vec2::ZERO, 0.0_f32, 0_usize);
        // Where the bore points as each shot leaves: the look and the
        // spring together.
        let mut left = Vec::new();
        while now < 30.0 * every + 1.0 {
            // The shots of this frame leave at their own moments.
            let end = now + dt;
            let mut at = now;
            while fired < 30 && (fired as f32) * every < end {
                let when = (fired as f32 * every).max(at);
                look += recoil.advance(tuning, when - at);
                at = when;
                let offset = recoil.offset();
                left.push(look + Vec2::new(offset.rise, offset.turn));
                recoil.shot(tuning, shot);
                fired += 1;
            }
            look += recoil.advance(tuning, end - at);
            now = end;
        }
        assert!(recoil.still() || recoil.offset().rise.abs() < 1e-3);
        assert!((look - recoil.climbed).length() < 1e-3);
        (left, look)
    }

    /// Thirty rounds on automatic, untouched: the look ends within a
    /// band, the first three shots climb the most, and the whole of it
    /// is the same at 30, 60 and 144 frames a second.
    #[test]
    fn a_burst_climbs_the_same_at_any_frame_rate() {
        let mut bench = Bench::new();
        let rifle = bench.rifle("BRN-180 default", 30);
        let shot = bench.shot(rifle);
        let tuning = &bench.tuning;
        let (left, end) = burst(tuning, shot, 11, 60.0);
        println!(
            "30 rounds, default build, aimed standing: the look ends {:.2} deg up, {:+.2} deg \
             to the right; the 30th shot leaves {:.2} deg up",
            end.x, end.y, left[29].x
        );
        for (index, at) in left.iter().enumerate().take(8) {
            println!(
                "  shot {}: {:.2} deg up, {:+.2} right",
                index + 1,
                at.x,
                at.y
            );
        }
        // The band: with the starting values the look climbs between 3
        // and 5 degrees and wanders less than 1.5 to either side.
        assert!((3.0..5.0).contains(&end.x), "{}", end.x);
        assert!(end.y.abs() < 1.5, "{}", end.y);
        // The same burst again is the same burst.
        assert_eq!(burst(tuning, shot, 11, 60.0).1, end);
        assert_ne!(burst(tuning, shot, 12, 60.0).1, end);
        for hz in [30.0, 144.0] {
            let (other_left, other) = burst(tuning, shot, 11, hz);
            let off = (other - end).length() / end.length();
            assert!(off < 0.02, "{hz}: the look ends {other} against {end}");
            for (a, b) in left.iter().zip(&other_left) {
                assert!(
                    (*a - *b).length() < 0.02 * end.length(),
                    "{hz}: a shot left at {b} against {a}"
                );
            }
        }
        // The climb of each shot, by what the burst owes the look: the
        // first three the most, then less, down to the sustained share.
        let factor = |before| tuning.burst.factor(before);
        assert_eq!((factor(0), factor(2)), (1.0, 1.0));
        assert!(factor(3) < 1.0 && factor(3) > factor(4));
        assert_eq!(factor(4), tuning.burst.sustained);
        assert_eq!(factor(29), 0.45);
        // And a pause starts it again.
        let mut recoil = Recoil::new(3);
        for _ in 0..6 {
            recoil.shot(tuning, shot);
            recoil.advance(tuning, 60.0 / 700.0);
        }
        let late = recoil.last.rise;
        recoil.advance(tuning, 0.5);
        recoil.shot(tuning, shot);
        assert!(recoil.last.rise > late * 1.5);
    }

    /// Nothing moves while the clock is stopped, and a kicked rifle is
    /// turned about its butt: the butt stays, the muzzle goes up and to
    /// the right, and all of it comes back.
    #[test]
    fn the_kick_is_about_the_butt() {
        let tuning = RecoilTuning::from_repository();
        let mut recoil = Recoil::new(1);
        recoil.shot(
            &tuning,
            Shot {
                impulse: 5.0,
                kick_ms: 1.4,
                climb: 1.0,
            },
        );
        recoil.advance(&tuning, 0.02);
        let was = recoil.clone();
        assert_eq!(recoil.advance(&tuning, 0.0), Vec2::ZERO);
        assert_eq!(recoil, was);

        let at = Transform::from_xyz(0.3, 1.4, -0.2).with_rotation(Quat::from_rotation_y(0.7));
        let (butt, muzzle) = (Vec3::new(0.0, 0.086, 0.34), Vec3::new(0.0, 0.086, -0.5));
        assert_eq!(kicked(at, butt, 0.0, 0.0, 0.0), at);
        let up = kicked(at, butt, 0.0, 0.02, 0.0);
        assert!(up.transform_point(butt).distance(at.transform_point(butt)) < 1e-6);
        let moved = up.transform_point(muzzle) - at.transform_point(muzzle);
        assert!(moved.y > 0.015 && moved.y < 0.018, "{moved}");
        let right = kicked(at, butt, 0.0, 0.0, 0.02);
        let moved = right.transform_point(muzzle) - at.transform_point(muzzle);
        assert!(moved.dot(at.rotation * Vec3::X) > 0.015, "{moved}");
        let back = kicked(at, butt, 0.01, 0.0, 0.0);
        let moved = back.transform_point(muzzle) - at.transform_point(muzzle);
        assert!((moved.dot(at.rotation * Vec3::Z) - 0.01).abs() < 1e-6);
    }
}
