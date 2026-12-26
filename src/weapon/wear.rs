/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What use does to a weapon (handoff W6): the data of it
//! (`assets/data/weapon_wear.ron`), what is kept of each weapon between
//! shots ([`Kept`]: its heat, as [`super::heat`] has it), and what that
//! makes of a shot ([`shoots`]: a factor on the group and on the
//! bullet's speed, both 1.0 for a weapon that is cold and new).
//!
//! The inventory knows none of this. What a part is to a weapon (its
//! barrel, its handguard, what is on its muzzle) is said here by item
//! id, and checked against the item data when the game starts.

use std::collections::HashMap;

use bevy::prelude::*;
use serde::Deserialize;

use super::{
    action::Bolt,
    effects::{Rgb, Wisp, pool::Dice},
    fire::{self, Triggers},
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
}

/// What the data says of a load (`loads`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadWear {
    /// What a shot of it leaves in the barrel, joules.
    #[serde(default)]
    pub heat_j: Option<f32>,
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
    /// The weapon's own sequence of chances, seeded by its instance so
    /// that what happens to it can be repeated.
    pub dice: Dice,
}

impl Worn {
    pub fn new(weapon: ItemId, air: f32) -> Self {
        Self {
            heat: Heat::at(air),
            dice: Dice::new(u64::from(weapon.0) ^ 0x57_36),
        }
    }
}

/// The heat of every weapon that has been fired, by its instance.
#[derive(Resource, Default, Debug)]
pub struct Kept(HashMap<ItemId, Worn>);

impl Kept {
    pub fn get(&self, weapon: ItemId) -> Option<&Worn> {
        self.0.get(&weapon)
    }

    /// What is kept of a weapon, begun at the air's temperature if
    /// nothing was.
    pub fn of(&mut self, weapon: ItemId, air: f32) -> &mut Worn {
        self.0
            .entry(weapon)
            .or_insert_with(|| Worn::new(weapon, air))
    }

    /// The weapons whose barrels are at least this hot.
    pub fn hot(&self, from: f32) -> Vec<ItemId> {
        let mut hot: Vec<ItemId> = self
            .0
            .iter()
            .filter(|(_, worn)| worn.heat.barrel >= from)
            .map(|(weapon, _)| *weapon)
            .collect();
        hot.sort();
        hot
    }

    /// Lets go of what no longer exists.
    pub fn keep(&mut self, items: &Items) {
        self.0.retain(|weapon, _| items.get(*weapon).is_some());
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

/// What the weapon as it is now makes of a shot.
pub fn shoots(tuning: &WearTuning, kept: &Kept, weapon: ItemId) -> Shoots {
    let hot = kept
        .get(weapon)
        .map_or(1.0, |worn| tuning.heat.group(worn.heat.barrel));
    Shoots {
        group: hot,
        speed: 1.0,
    }
}

/// A shot of `load` left a weapon: its heat. A barrel that is too hot
/// is ruined.
pub fn fired(
    items: &mut Items,
    defs: &Definitions,
    worn: &mut Wearing,
    weapon: ItemId,
    load: DefId,
) {
    let fitted = Fitted::of(items, defs, worn.tuning, weapon);
    let Some(masses) = fitted.masses(items, defs) else {
        return;
    };
    let heat = &worn.tuning.heat;
    let air = worn.air.temperature;
    let state = worn.kept.of(weapon, air);
    state
        .heat
        .shot(heat, worn.tuning.shot_heat_j(defs, load), &masses, air);
    if heat.ruined(state.heat.barrel)
        && let Some(barrel) = fitted.barrel
    {
        items.set_condition(barrel, 0.0);
    }
}

/// When the weapons cool, on the fixed step.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WearSystems;

/// Lets every weapon that has been fired cool toward the air.
fn cool(
    time: Res<Time>,
    tuning: Res<WearTuning>,
    weather: Option<Res<WeatherState>>,
    (items, defs, triggers): (Res<Items>, Res<Definitions>, Res<Triggers>),
    mut kept: ResMut<Kept>,
) {
    if kept.0.is_empty() {
        return;
    }
    let dt = time.delta_secs();
    let air = air(weather.as_deref());
    let kept = kept.bypass_change_detection();
    for (weapon, worn) in kept.0.iter_mut() {
        // What is as cold as the air stays with the air.
        if worn.heat.cold(air.temperature, COLD) {
            let device = worn.heat.device.is_some();
            worn.heat = Heat::at(air.temperature);
            worn.heat.fit(device, air.temperature);
            continue;
        }
        let open = fire::read(&items, &defs, &triggers, *weapon)
            .is_some_and(|action| action.bolt == Bolt::Locked);
        // A weapon put away in a pack is out of the wind and the rain.
        let exposed = items
            .get(items.root(*weapon))
            .is_some_and(|root| !matches!(root.loc, Location::Cell(..)));
        let around = if exposed {
            air
        } else {
            Air::still(air.temperature)
        };
        worn.heat.cool(&tuning.heat, &around, open, dt);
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

    /// A cold weapon shoots as its parts have it; a hot barrel opens
    /// the group.
    #[test]
    fn a_hot_barrel_opens_the_group() {
        let tuning = WearTuning::from_repository();
        let mut kept = Kept::default();
        let rifle = ItemId(7);
        assert_eq!(
            shoots(&tuning, &kept, rifle),
            Shoots {
                group: 1.0,
                speed: 1.0
            }
        );
        kept.of(rifle, 9.0).heat.barrel = 450.0;
        assert_eq!(shoots(&tuning, &kept, rifle).group, 1.6);
        assert_eq!(kept.hot(350.0), [rifle]);
        assert!(kept.hot(451.0).is_empty());
    }
}
