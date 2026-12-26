/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What use does to a weapon (handoff W6): the data of it
//! (`assets/data/weapon_wear.ron`), what is kept of each weapon between
//! shots ([`Kept`]: its heat, as [`super::heat`] has it, and its
//! fouling), what a shot wears off its parts ([`fired`]: the condition
//! of each part is the inventory's own, `Instance.condition`), and what
//! all that makes of a shot ([`shoots`]: a factor on the group and on
//! the bullet's speed, both 1.0 for a weapon that is cold and new).
//!
//! The inventory knows none of this. What a part is to a weapon (its
//! barrel, its handguard, what is on its muzzle) is said here by item
//! id, and checked against the item data when the game starts.

use std::collections::{HashMap, VecDeque};

use bevy::prelude::*;
use serde::Deserialize;

use super::{
    action::Malfunction,
    effects::{Rgb, Wisp, pool::Dice},
    faults::{self, FaultTuning},
    heat::{Air, Device, Heat, HeatTuning, Masses},
};
use crate::{
    core::tiered_textures::on_disk,
    inventory::{
        Definitions, Items,
        defs::DefId,
        fitting,
        instance::{ItemId, Location},
    },
    weather::WeatherState,
};

const WEAR_FILE: &str = "data/weapon_wear.ron";

/// How warm a weapon may be over the air and still be called cold.
const COLD: f32 = 0.5;

/// What a part is to the weapon it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum Role {
    Barrel,
    /// The upper receiver, with its bolt.
    Upper,
    Handguard,
    /// A muzzle device that is not a suppressor.
    Muzzle,
    Suppressor,
    Magazine,
}

/// What the data says of a part (`parts`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartWear {
    pub role: Role,
    /// The condition a shot takes off it (a magazine: a round fed).
    #[serde(default)]
    pub wear: f32,
}

/// What the data says of a load (`loads`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadWear {
    /// What a shot of it leaves in the barrel, joules.
    #[serde(default)]
    pub heat_j: Option<f32>,
    /// What it multiplies the wear of a shot by.
    #[serde(default = "one")]
    pub wear: f32,
    /// What it multiplies the chance of a stoppage by.
    #[serde(default = "one")]
    pub stoppage: f32,
    /// The chance that a round of it does not go off, where that is
    /// not the `dud` of `faults`.
    #[serde(default)]
    pub dud: Option<f32>,
}

fn one() -> f32 {
    1.0
}

/// How a weapon fouls (`fouling`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FoulingTuning {
    /// What a shot adds, of 1.
    pub per_shot: f32,
    /// Times as much with a suppressor fitted.
    pub suppressed: f32,
}

/// What a worn barrel does to a shot (`barrel`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarrelTuning {
    /// The condition at which it is as bad as it gets.
    pub worn_at: f32,
    /// What the group is multiplied by there.
    pub group: f32,
    /// The share of the bullet's speed that is lost there.
    pub speed_loss: f32,
}

/// What heat looks like (`hot`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HotTuning {
    pub wisps_per_s: f32,
    pub wisp: Wisp,
    pub muzzle_thick: f32,
    pub muzzle_life: f32,
    pub glow: Rgb,
    pub glow_most: f32,
}

/// `weapon_wear.ron`.
#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WearTuning {
    pub heat: HeatTuning,
    pub hot: HotTuning,
    pub parts: HashMap<String, PartWear>,
    pub loads: HashMap<String, LoadWear>,
    pub fouling: FoulingTuning,
    pub barrel: BarrelTuning,
    /// A weapon whose barrel or upper is under this condition does not
    /// fire.
    pub unfit_below: f32,
    /// Stoppages.
    pub faults: FaultTuning,
}

impl WearTuning {
    pub fn load() -> Self {
        let path = on_disk(WEAR_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        assert!(
            tuning.heat.sound(),
            "{WEAR_FILE}: the heat's times and weights are above zero"
        );
        assert!(
            (0.0..100.0).contains(&tuning.barrel.worn_at)
                && tuning.barrel.group >= 1.0
                && (0.0..1.0).contains(&tuning.barrel.speed_loss),
            "{WEAR_FILE}: a worn barrel shoots wider and slower, not otherwise"
        );
        assert!(
            tuning.faults.sound(),
            "{WEAR_FILE}: the stoppage tables rise and the chances are chances"
        );
        tuning
    }

    /// Complains of every id that names no item, once, as the game
    /// starts: a part renamed in the item data would otherwise silently
    /// stop taking heat.
    pub fn check(&self, defs: &Definitions) {
        for id in self.parts.keys().chain(self.loads.keys()) {
            assert!(
                defs.find(id).is_some(),
                "{WEAR_FILE}: no item {id} in the item data"
            );
        }
    }

    /// What a part of this definition is to its weapon.
    pub fn role(&self, defs: &Definitions, def: DefId) -> Option<Role> {
        self.parts
            .get(defs.get(def).id.as_str())
            .map(|part| part.role)
    }

    /// What a part of this definition loses to a shot.
    fn wear_of(&self, defs: &Definitions, def: DefId) -> f32 {
        self.parts
            .get(defs.get(def).id.as_str())
            .map_or(0.0, |part| part.wear)
    }

    /// What a shot of this load multiplies the wear by.
    pub fn load_wear(&self, defs: &Definitions, load: DefId) -> f32 {
        self.loads
            .get(defs.get(load).id.as_str())
            .map_or(1.0, |load| load.wear)
    }

    /// What a round of this load multiplies the chance of a stoppage by.
    pub fn load_stoppage(&self, defs: &Definitions, load: DefId) -> f32 {
        self.loads
            .get(defs.get(load).id.as_str())
            .map_or(1.0, |load| load.stoppage)
    }

    /// The chance that a round of this load does not go off.
    pub fn dud(&self, defs: &Definitions, load: DefId) -> f32 {
        self.loads
            .get(defs.get(load).id.as_str())
            .and_then(|load| load.dud)
            .unwrap_or(self.faults.dud)
    }

    /// What a shot of this load leaves in the barrel, joules.
    pub fn shot_heat_j(&self, defs: &Definitions, load: DefId) -> f32 {
        self.loads
            .get(defs.get(load).id.as_str())
            .and_then(|load| load.heat_j)
            .unwrap_or(self.heat.shot_heat_j)
    }
}

#[cfg(test)]
impl WearTuning {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(include_str!("../../assets/data/weapon_wear.ron"), WEAR_FILE)
    }
}

/// The parts of a weapon's tree that take heat and wear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fitted {
    pub barrel: Option<ItemId>,
    pub upper: Option<ItemId>,
    pub handguard: Option<ItemId>,
    pub muzzle: Option<ItemId>,
    pub suppressor: Option<ItemId>,
    pub magazine: Option<ItemId>,
}

impl Fitted {
    pub fn of(items: &Items, defs: &Definitions, tuning: &WearTuning, weapon: ItemId) -> Self {
        let mut fitted = Self::default();
        for part in fitting::parts(items, defs, weapon) {
            let Some(role) = items.get(part).and_then(|item| tuning.role(defs, item.def)) else {
                continue;
            };
            let place = match role {
                Role::Barrel => &mut fitted.barrel,
                Role::Upper => &mut fitted.upper,
                Role::Handguard => &mut fitted.handguard,
                Role::Muzzle => &mut fitted.muzzle,
                Role::Suppressor => &mut fitted.suppressor,
                Role::Magazine => &mut fitted.magazine,
            };
            place.get_or_insert(part);
        }
        fitted
    }

    /// What of it takes a shot's heat; nothing without a barrel.
    pub fn masses(&self, items: &Items, defs: &Definitions) -> Option<Masses> {
        let kg = |part: ItemId| items.get(part).map(|item| defs.get(item.def).weight_kg);
        let device = match (self.suppressor, self.muzzle) {
            (Some(suppressor), _) => kg(suppressor).map(|kg| Device {
                kg,
                suppressor: true,
            }),
            (None, Some(muzzle)) => kg(muzzle).map(|kg| Device {
                kg,
                suppressor: false,
            }),
            (None, None) => None,
        };
        Some(Masses {
            barrel_kg: kg(self.barrel?)?,
            device,
        })
    }
}

/// What is kept of one weapon between shots.
#[derive(Clone, Debug, PartialEq)]
pub struct Worn {
    pub heat: Heat,
    /// How fouled it is, 0 to 1. Only cleaning takes it down.
    pub fouling: f32,
    /// The weapon's own sequence of chances, seeded by its instance so
    /// that what happens to it can be repeated.
    pub dice: Dice,
    /// The case that stayed in has stayed in once more already.
    pub retried: bool,
    /// The stoppage that is to happen at its next step, whatever the
    /// chances (the Weapon tab's).
    pub force: Option<Malfunction>,
    /// Whoever holds it has looked into the chamber since it stopped,
    /// and knows what stopped it.
    pub looked: bool,
    /// Shots fired since it was first worked.
    pub shots: u32,
    /// Its bolt is on the catch, as its action was last left: the air
    /// is in the barrel, and it cools the faster.
    pub open: bool,
    /// Its last stoppages, the newest last: the kind, and the shot it
    /// came at.
    pub recent: VecDeque<(Malfunction, u32)>,
}

/// How many stoppages of a weapon are remembered.
pub const REMEMBERED: usize = 10;

impl Worn {
    pub fn new(weapon: ItemId, air: f32) -> Self {
        Self {
            heat: Heat::at(air),
            fouling: 0.0,
            dice: Dice::new(u64::from(weapon.0) ^ 0x57_36),
            retried: false,
            force: None,
            looked: false,
            shots: 0,
            open: false,
            recent: VecDeque::new(),
        }
    }

    /// It stopped.
    pub fn stopped(&mut self, kind: Malfunction) {
        self.looked = false;
        self.retried = false;
        if self.recent.len() == REMEMBERED {
            self.recent.pop_front();
        }
        self.recent.push_back((kind, self.shots));
    }

    /// And was cleared.
    pub fn cleared(&mut self) {
        self.looked = false;
        self.retried = false;
    }
}

/// The heat, the fouling and the chances of every weapon that has been
/// worked, by its instance.
#[derive(Resource, Default, Debug)]
pub struct Kept {
    weapons: HashMap<ItemId, Worn>,
    /// No stoppage is drawn for: weapons stop only when made to (the
    /// Weapon tab's switch, and the benches of tests that are not about
    /// stoppages).
    pub dependable: bool,
}

impl Kept {
    pub fn get(&self, weapon: ItemId) -> Option<&Worn> {
        self.weapons.get(&weapon)
    }

    pub fn get_mut(&mut self, weapon: ItemId) -> Option<&mut Worn> {
        self.weapons.get_mut(&weapon)
    }

    /// What is kept of a weapon, begun at the air's temperature if
    /// nothing was.
    pub fn of(&mut self, weapon: ItemId, air: f32) -> &mut Worn {
        self.weapons
            .entry(weapon)
            .or_insert_with(|| Worn::new(weapon, air))
    }

    /// The weapons whose barrels are at least this hot.
    pub fn hot(&self, from: f32) -> Vec<ItemId> {
        let mut hot: Vec<ItemId> = self
            .weapons
            .iter()
            .filter(|(_, worn)| worn.heat.barrel >= from)
            .map(|(weapon, _)| *weapon)
            .collect();
        hot.sort();
        hot
    }

    /// Lets go of what no longer exists.
    pub fn keep(&mut self, items: &Items) {
        self.weapons
            .retain(|weapon, _| items.get(*weapon).is_some());
    }
}

#[cfg(test)]
impl Kept {
    /// For a bench whose weapons never stop of themselves.
    pub fn dependable() -> Self {
        Self {
            dependable: true,
            ..Self::default()
        }
    }
}

/// What a weapon's chances of stopping come from, as it stands.
pub fn state(items: &Items, kept: &Kept, fitted: &Fitted, weapon: ItemId) -> faults::State {
    let condition = |part: Option<ItemId>| part.and_then(|part| Some(items.get(part)?.condition));
    let worn = kept.get(weapon);
    faults::State {
        upper: condition(fitted.upper).unwrap_or(100.0),
        fouling: worn.map_or(0.0, |worn| worn.fouling),
        barrel_c: worn.map_or(0.0, |worn| worn.heat.barrel),
        magazine: condition(fitted.magazine),
        load: 1.0,
    }
}

/// What works a weapon needs of the wear: the data, what is kept, and
/// the air it is in.
pub struct Wearing<'a> {
    pub tuning: &'a WearTuning,
    pub kept: &'a mut Kept,
    pub air: Air,
}

/// The air as the weather has it; a still autumn day without any.
pub fn air(weather: Option<&WeatherState>) -> Air {
    weather.map_or_else(Air::default, |weather| Air {
        temperature: weather.temperature,
        wind_ms: weather.wind_speed,
        rain_mm_h: weather.precipitation,
    })
}

/// What a weapon's state makes of a shot: what the group and the
/// bullet's speed are multiplied by. Both 1.0 when it is cold and new.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shoots {
    pub group: f32,
    pub speed: f32,
}

/// What the condition of a weapon's barrel makes of a shot, whatever
/// its heat: the Modding window's figures follow it.
pub fn worn(items: &Items, defs: &Definitions, tuning: &WearTuning, weapon: ItemId) -> Shoots {
    let condition = Fitted::of(items, defs, tuning, weapon)
        .barrel
        .and_then(|barrel| items.get(barrel))
        .map_or(100.0, |barrel| barrel.condition);
    let of = &tuning.barrel;
    let share = ((100.0 - condition) / (100.0 - of.worn_at)).clamp(0.0, 1.0);
    Shoots {
        group: 1.0 + (of.group - 1.0) * share,
        speed: 1.0 - of.speed_loss * share,
    }
}

/// What the weapon as it is now makes of a shot: its barrel's
/// condition, and its heat.
pub fn shoots(
    items: &Items,
    defs: &Definitions,
    tuning: &WearTuning,
    kept: &Kept,
    weapon: ItemId,
) -> Shoots {
    let worn = worn(items, defs, tuning, weapon);
    let hot = kept
        .get(weapon)
        .map_or(1.0, |worn| tuning.heat.group(worn.heat.barrel));
    Shoots {
        group: worn.group * hot,
        ..worn
    }
}

/// The part for which a weapon will not fire: its barrel or its upper,
/// worn out.
pub fn unfit(items: &Items, tuning: &WearTuning, fitted: &Fitted) -> Option<Role> {
    let worn_out = |part: Option<ItemId>| {
        part.and_then(|part| items.get(part))
            .is_some_and(|part| part.condition < tuning.unfit_below)
    };
    if worn_out(fitted.barrel) {
        Some(Role::Barrel)
    } else if worn_out(fitted.upper) {
        Some(Role::Upper)
    } else {
        None
    }
}

/// Takes so much condition off a part.
fn wear_off(items: &mut Items, part: Option<ItemId>, loss: f32) {
    if loss <= 0.0 {
        return;
    }
    if let Some(now) = part.and_then(|part| Some((part, items.get(part)?.condition))) {
        items.set_condition(now.0, now.1 - loss);
    }
}

/// A shot of `load` left a weapon: what it wears off the parts that
/// take it (more for a hard load and from a hot barrel), its fouling,
/// and its heat. A barrel that is too hot is ruined.
pub fn fired(
    items: &mut Items,
    defs: &Definitions,
    worn: &mut Wearing,
    weapon: ItemId,
    load: DefId,
) {
    let tuning = worn.tuning;
    let fitted = Fitted::of(items, defs, tuning, weapon);
    let air = worn.air.temperature;
    let state = worn.kept.of(weapon, air);
    // As hot as the barrel was when the shot went down it.
    let times = tuning.load_wear(defs, load) * tuning.heat.wear(state.heat.barrel);
    for part in [
        fitted.barrel,
        fitted.upper,
        fitted.muzzle,
        fitted.suppressor,
    ] {
        let wear = part
            .and_then(|part| items.get(part))
            .map_or(0.0, |part| tuning.wear_of(defs, part.def));
        wear_off(items, part, wear * times);
    }
    let fouls = tuning.fouling.per_shot
        * if fitted.suppressor.is_some() {
            tuning.fouling.suppressed
        } else {
            1.0
        };
    state.fouling = (state.fouling + fouls).min(1.0);
    let Some(masses) = fitted.masses(items, defs) else {
        return;
    };
    state
        .heat
        .shot(&tuning.heat, tuning.shot_heat_j(defs, load), &masses, air);
    if tuning.heat.ruined(state.heat.barrel)
        && let Some(barrel) = fitted.barrel
    {
        items.set_condition(barrel, 0.0);
    }
}

/// The bolt took a round out of a weapon's magazine: the magazine's
/// wear.
pub fn fed(items: &mut Items, defs: &Definitions, tuning: &WearTuning, weapon: ItemId) {
    let magazine = Fitted::of(items, defs, tuning, weapon).magazine;
    let wear = magazine
        .and_then(|magazine| items.get(magazine))
        .map_or(0.0, |magazine| tuning.wear_of(defs, magazine.def));
    wear_off(items, magazine, wear);
}

/// When the weapons cool, on the fixed step.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WearSystems;

/// Lets every weapon that has been fired cool toward the air.
fn cool(
    time: Res<Time>,
    tuning: Res<WearTuning>,
    weather: Option<Res<WeatherState>>,
    items: Res<Items>,
    mut kept: ResMut<Kept>,
) {
    if kept.weapons.is_empty() {
        return;
    }
    let air = air(weather.as_deref());
    cool_all(
        kept.bypass_change_detection(),
        &tuning,
        &air,
        &items,
        time.delta_secs(),
    );
}

/// A step of cooling for every weapon that is kept.
pub fn cool_all(kept: &mut Kept, tuning: &WearTuning, air: &Air, items: &Items, dt: f32) {
    let air = *air;
    for (weapon, worn) in kept.weapons.iter_mut() {
        // What is as cold as the air stays with the air.
        if worn.heat.cold(air.temperature, COLD) {
            let device = worn.heat.device.is_some();
            worn.heat = Heat::at(air.temperature);
            worn.heat.fit(device, air.temperature);
            continue;
        }
        // A weapon put away in a pack is out of the wind and the rain.
        let exposed = items
            .get(items.root(*weapon))
            .is_some_and(|root| !matches!(root.loc, Location::Cell(..)));
        let around = if exposed {
            air
        } else {
            Air::still(air.temperature)
        };
        worn.heat.cool(&tuning.heat, &around, worn.open, dt);
    }
}

fn check_data(tuning: Res<WearTuning>, defs: Res<Definitions>) {
    tuning.check(&defs);
}

pub(super) fn build(app: &mut App) {
    app.insert_resource(WearTuning::load())
        .init_resource::<Kept>()
        .add_systems(Startup, check_data)
        .add_systems(FixedUpdate, cool.in_set(WearSystems));
}

/// Whether the systems here can be run at all.
#[cfg(test)]
pub fn check_systems(world: &mut World) {
    use bevy::ecs::system::IntoSystem;
    IntoSystem::into_system(cool).initialize(world);
    IntoSystem::into_system(check_data).initialize(world);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::fitting::{Builds, assemble};

    /// The file reads and names real items, and every part of the full
    /// build that takes heat is found by what it is.
    #[test]
    fn the_data_is_whole() {
        let tuning = WearTuning::from_repository();
        let defs = Definitions::from_repository();
        tuning.check(&defs);
        let builds = Builds::from_repository(&defs);
        let mut items = Items::default();
        let rifle = assemble(&mut items, &defs, &builds.0[0], Location::World);
        let fitted = Fitted::of(&items, &defs, &tuning, rifle);
        assert!(
            fitted.barrel.is_some()
                && fitted.upper.is_some()
                && fitted.handguard.is_some()
                && fitted.magazine.is_some(),
            "{fitted:?}"
        );
        let masses = fitted.masses(&items, &defs).unwrap();
        assert_eq!(masses.barrel_kg, 0.75);
        // The full build has the suppressor over its compensator: the
        // suppressor is the muzzle's body.
        let full = assemble(&mut items, &defs, &builds.0[1], Location::World);
        let fitted = Fitted::of(&items, &defs, &tuning, full);
        assert!(fitted.suppressor.is_some() && fitted.muzzle.is_some());
        assert_eq!(
            fitted.masses(&items, &defs).unwrap().device,
            Some(Device {
                kg: 0.39,
                suppressor: true
            })
        );
        let m193 = defs.find("AMMO_556X45_M193").unwrap();
        let m855 = defs.find("AMMO_556X45_M855").unwrap();
        assert_eq!(
            (
                tuning.shot_heat_j(&defs, m193),
                tuning.shot_heat_j(&defs, m855)
            ),
            (1750.0, 1900.0)
        );
    }

    /// A cold new weapon shoots as its parts have it; a hot barrel
    /// opens the group; a worn one opens it and slows the bullet, down
    /// to condition 20 and no worse.
    #[test]
    fn heat_and_wear_open_the_group() {
        let tuning = WearTuning::from_repository();
        let defs = Definitions::from_repository();
        let builds = Builds::from_repository(&defs);
        let mut items = Items::default();
        let rifle = assemble(&mut items, &defs, &builds.0[0], Location::World);
        let barrel = Fitted::of(&items, &defs, &tuning, rifle).barrel.unwrap();
        let mut kept = Kept::default();
        let new = Shoots {
            group: 1.0,
            speed: 1.0,
        };
        assert_eq!(shoots(&items, &defs, &tuning, &kept, rifle), new);
        kept.of(rifle, 9.0).heat.barrel = 450.0;
        assert_eq!(shoots(&items, &defs, &tuning, &kept, rifle).group, 1.6);
        assert_eq!(worn(&items, &defs, &tuning, rifle), new, "heat is not wear");
        assert_eq!(kept.hot(350.0), [rifle]);
        assert!(kept.hot(451.0).is_empty());
        // Half way from new to worn out.
        items.set_condition(barrel, 60.0);
        let half = worn(&items, &defs, &tuning, rifle);
        assert!((half.group - 2.0).abs() < 1e-5 && (half.speed - 0.98).abs() < 1e-5);
        let both = shoots(&items, &defs, &tuning, &kept, rifle);
        assert!((both.group - 3.2).abs() < 1e-5 && both.speed == half.speed);
        for condition in [20.0, 10.0, 0.0] {
            items.set_condition(barrel, condition);
            let at = worn(&items, &defs, &tuning, rifle);
            assert!((at.group - 3.0).abs() < 1e-5 && (at.speed - 0.96).abs() < 1e-5);
        }
        // Without a barrel there is nothing to be worn.
        fitting::remove(&mut items, barrel).unwrap();
        assert_eq!(worn(&items, &defs, &tuning, rifle), new);
    }

    /// The handoff's wear: 25,000 rounds to the end of a barrel, the
    /// upper a little slower, a suppressor faster; a hard load and a
    /// hot barrel take more; fouling a shot at a time, twice as fast
    /// under a suppressor, and never past one.
    #[test]
    fn a_shot_wears_and_fouls() {
        let tuning = WearTuning::from_repository();
        let defs = Definitions::from_repository();
        let builds = Builds::from_repository(&defs);
        let load = |id: &str| defs.find(id).unwrap();
        let ball = load("AMMO_556X45_M855");
        let condition =
            |items: &Items, part: Option<ItemId>| items.get(part.unwrap()).unwrap().condition;
        // One shot of ball from a cold barrel, with and without the
        // suppressor.
        for (build, suppressed) in [(0, false), (1, true)] {
            let mut items = Items::default();
            let rifle = assemble(&mut items, &defs, &builds.0[build], Location::World);
            let fitted = Fitted::of(&items, &defs, &tuning, rifle);
            assert_eq!(fitted.suppressor.is_some(), suppressed);
            let mut kept = Kept::default();
            let mut wearing = Wearing {
                tuning: &tuning,
                kept: &mut kept,
                air: Air::still(9.0),
            };
            fired(&mut items, &defs, &mut wearing, rifle, ball);
            let lost = |part: Option<ItemId>| 100.0 - condition(&items, part);
            assert!((lost(fitted.barrel) - 0.004).abs() < 1e-5);
            assert!((lost(fitted.upper) - 0.003).abs() < 1e-5);
            assert!((lost(fitted.muzzle) - 0.001).abs() < 1e-5);
            if suppressed {
                assert!((lost(fitted.suppressor) - 0.006).abs() < 1e-5);
            }
            assert_eq!(condition(&items, fitted.magazine), 100.0);
            assert_eq!(condition(&items, fitted.handguard), 100.0);
            let fouling = kept.get(rifle).unwrap().fouling;
            let asked = if suppressed { 0.0024 } else { 0.0012 };
            assert!((fouling - asked).abs() < 1e-6, "{fouling}");
        }
        // The loads, and the heat.
        let lost_to = |id: &str, barrel_c: f32| {
            let mut items = Items::default();
            let rifle = assemble(&mut items, &defs, &builds.0[0], Location::World);
            let fitted = Fitted::of(&items, &defs, &tuning, rifle);
            let mut kept = Kept::default();
            kept.of(rifle, 9.0).heat.barrel = barrel_c;
            let mut wearing = Wearing {
                tuning: &tuning,
                kept: &mut kept,
                air: Air::still(9.0),
            };
            fired(&mut items, &defs, &mut wearing, rifle, load(id));
            100.0 - condition(&items, fitted.barrel)
        };
        let base = lost_to("AMMO_556X45_M855", 9.0);
        for (id, times) in [
            ("AMMO_556X45_M193", 1.0),
            ("AMMO_556X45_M856", 1.0),
            ("AMMO_556X45_M855A1", 1.3),
            ("AMMO_556X45_M995", 1.6),
            ("AMMO_556X45_SSAAP", 1.6),
        ] {
            assert!((lost_to(id, 9.0) / base - times).abs() < 0.01, "{id}");
        }
        assert!((lost_to("AMMO_556X45_M855", 300.0) / base - 2.0).abs() < 0.01);
        assert!((lost_to("AMMO_556X45_M855", 500.0) / base - 4.0).abs() < 0.01);
        assert!((lost_to("AMMO_556X45_M995", 500.0) / base - 6.4).abs() < 0.02);
        // To the end: fouling stops at one, and a barrel is worn out in
        // 25,000 rounds (the heat held off it).
        let mut items = Items::default();
        let rifle = assemble(&mut items, &defs, &builds.0[0], Location::World);
        let fitted = Fitted::of(&items, &defs, &tuning, rifle);
        let mut kept = Kept::default();
        let mut shots = 0;
        while condition(&items, fitted.barrel) > 0.0 {
            let mut wearing = Wearing {
                tuning: &tuning,
                kept: &mut kept,
                air: Air::still(9.0),
            };
            fired(&mut items, &defs, &mut wearing, rifle, ball);
            kept.of(rifle, 9.0).heat = Heat::at(9.0);
            shots += 1;
            assert!(shots < 30_000);
        }
        println!("a barrel is worn out in {shots} rounds of ball, cold");
        assert!((shots as f32 / 25_000.0 - 1.0).abs() < 0.01, "{shots}");
        assert_eq!(kept.get(rifle).unwrap().fouling, 1.0);
        assert_eq!(unfit(&items, &tuning, &fitted), Some(Role::Barrel));
        // A magazine wears by the rounds it feeds.
        fed(&mut items, &defs, &tuning, rifle);
        assert!((100.0 - condition(&items, fitted.magazine) - 0.002).abs() < 1e-5);
    }

    /// Under condition 5 a barrel or an upper still fits, and the
    /// weapon will not fire with it.
    #[test]
    fn a_worn_out_barrel_or_upper_is_unfit() {
        let tuning = WearTuning::from_repository();
        let defs = Definitions::from_repository();
        let builds = Builds::from_repository(&defs);
        let mut items = Items::default();
        let rifle = assemble(&mut items, &defs, &builds.0[0], Location::World);
        let fitted = Fitted::of(&items, &defs, &tuning, rifle);
        assert_eq!(unfit(&items, &tuning, &fitted), None);
        items.set_condition(fitted.upper.unwrap(), 4.9);
        assert_eq!(unfit(&items, &tuning, &fitted), Some(Role::Upper));
        items.set_condition(fitted.upper.unwrap(), 5.0);
        assert_eq!(unfit(&items, &tuning, &fitted), None);
        items.set_condition(fitted.barrel.unwrap(), 0.0);
        assert_eq!(unfit(&items, &tuning, &fitted), Some(Role::Barrel));
        // Nothing else stops it by its condition.
        items.set_condition(fitted.barrel.unwrap(), 100.0);
        items.set_condition(fitted.magazine.unwrap(), 0.0);
        items.set_condition(fitted.muzzle.unwrap(), 0.0);
        assert_eq!(unfit(&items, &tuning, &fitted), None);
        assert!(fitting::is_complete(&items, &defs, rifle), "it still fits");
    }
}
