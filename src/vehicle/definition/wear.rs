/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How a vehicle's parts wear and fail, as its data file has it (the
//! definition's `wear`, handoff V7): every rate and threshold of
//! `super::super::wear`. Conditions are 0 (gone) to 1 (new) here; the
//! inventory keeps the same thing as 0 to 100.

use serde::Deserialize;

/// The share of the way from `from` down to `to` that `value` has gone:
/// 0 at `from` and above, 1 at `to` and below.
pub fn fallen(value: f32, from: f32, to: f32) -> f32 {
    ((from - value) / (from - to)).clamp(0.0, 1.0)
}

/// Heat: what is added to the powertrain's `cooling`.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Heat {
    /// The share of the radiator's work its fan does standing still; the
    /// road's air does the rest, all of it from `ram_speed` m/s.
    pub fan: f32,
    pub ram_speed: f32,
    /// The share of its work a radiator at condition 0 still does.
    pub radiator_worst: f32,
    /// With the hood open the engine sheds this many times what it sheds
    /// to the still air.
    pub hood_open: f32,
    /// An engine with no water in it has less to warm: it warms this
    /// many times faster again.
    pub dry_heat: f32,
    /// Above `fluids.overheat_c` the engine gives this share of its
    /// torque; above `boil_c` this share, and the coolant boils off at
    /// `boil_lps` litres a second.
    pub hot_power: f32,
    pub boil_c: f32,
    pub boil_power: f32,
    pub boil_lps: f32,
    /// At `stop_c` it gives nothing. One that stopped there starts again
    /// below `restart_c`. Kept turning within `seize_band_c` of `stop_c`
    /// for `seize_s` seconds, it seizes.
    pub stop_c: f32,
    pub restart_c: f32,
    pub seize_s: f32,
    pub seize_band_c: f32,
    /// An engine is cold at `cold_c` and below and warm from `warm_c`.
    pub cold_c: f32,
    pub warm_c: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Oil {
    /// Litres an hour a new engine burns at `burn_rpm`, in proportion to
    /// its speed; one at condition `EngineWear::low_at` burns
    /// `burn_worn` times that.
    pub burn_lph: f32,
    pub burn_rpm: f32,
    pub burn_worn: f32,
    /// Below `fluids.oil_low` of its oil the engine wears this many
    /// times as fast.
    pub low_wear: f32,
    /// With none, at full load, it seizes in this many seconds (at idle
    /// in `dry_idle` times that), and its condition falls by `dry_wear`
    /// a second meanwhile.
    pub dry_s: f32,
    pub dry_idle: f32,
    pub dry_wear: f32,
    /// The pressure is this share thinner for each °C above `thin_c`,
    /// and down to `worn_pressure` of itself at condition 0.
    pub thin_c: f32,
    pub thin_per_c: f32,
    pub worn_pressure: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EngineWear {
    /// Condition lost for each hour it runs.
    pub per_hour: f32,
    /// Times that above `fast_rpm`, overheating, boiling, and driven
    /// hard (above `hard_rpm` or `hard_load`) while cold.
    pub fast_rpm: f32,
    pub fast: f32,
    pub hot: f32,
    pub boiling: f32,
    pub cold_hard: f32,
    pub hard_rpm: f32,
    pub hard_load: f32,
    /// The share of its torque it gives at condition `low_at`; below
    /// `dead_below` it does not run.
    pub torque_low: f32,
    pub low_at: f32,
    pub dead_below: f32,
    /// At condition 0 it takes this many times as long again to fire.
    pub start_worn: f32,
    /// How far the idle wanders at condition 0, rpm, and how often it
    /// changes, seconds.
    pub idle_wander_rpm: f32,
    pub idle_wander_s: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Plugs {
    /// Condition lost for each hour the engine runs; times `rich` with
    /// the choke out on a warm engine, and up to `worn_engine` times in
    /// an engine at condition 0.
    pub per_hour: f32,
    pub rich: f32,
    pub worn_engine: f32,
    /// Below `misfire_from` turns miss: `misfire_most` of them at
    /// `weak_below` under full load, `misfire_idle` of that at none.
    pub misfire_from: f32,
    pub misfire_most: f32,
    pub misfire_idle: f32,
    /// Below `misfire_from` it takes up to `start_slow` times as long
    /// again to fire. Below `weak_below` one cylinder is dead (the
    /// torque is `three_cylinders` of itself) and it fires only
    /// `start_chance` of the times it would.
    pub start_slow: f32,
    pub weak_below: f32,
    pub three_cylinders: f32,
    pub start_chance: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Choke {
    /// A cold engine wants the choke for this many seconds of running.
    pub stumble_s: f32,
    /// Too lean (cold, the choke in): it takes `lean_start` times as
    /// long again to fire, gives `lean_power` less of its torque and
    /// misses `lean_miss` of its turns, each by how lean it is.
    pub lean_start: f32,
    pub lean_power: f32,
    pub lean_miss: f32,
    /// Too rich (the choke out, warm): it burns `rich_fuel` more fuel
    /// and idles `rich_idle_rpm` faster.
    pub rich_fuel: f32,
    pub rich_idle_rpm: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BatteryWear {
    /// The share of its capacity a battery at condition 0 holds.
    pub capacity_worst: f32,
    /// What it cranks with is its condition to this power.
    pub crank_exponent: f32,
    /// Colder than `full_c` it cranks with `per_c` less for each °C.
    pub full_c: f32,
    pub per_c: f32,
    /// Below this strength the starter only clicks. From there up to
    /// full strength it turns with `torque_least` to all of its torque,
    /// and at that strength's share of its speed.
    pub click_below: f32,
    pub torque_least: f32,
    /// Each time the charge falls below `deep_below` the battery loses
    /// `deep_cost` of its condition.
    pub deep_below: f32,
    pub deep_cost: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RadiatorWear {
    /// It holds water down to condition `leak_from` and leaks
    /// `leak_most` litres a second at `leak_at`.
    pub leak_from: f32,
    pub leak_at: f32,
    pub leak_most: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TyreWear {
    /// Condition lost for each kilometre rolled, and times one more for
    /// each `slide_wear`th of slip (ratio and the slip angle's tangent
    /// together).
    pub per_km: f32,
    pub slide_wear: f32,
    /// Tread: all there above condition `tread_from`, gone at
    /// `tread_gone`. Gone, it cuts the grip on wet and loose ground by
    /// `tread_cut`; dry tarmac not at all.
    pub tread_from: f32,
    pub tread_gone: f32,
    pub tread_cut: f32,
    /// The chance of a puncture in a kilometre on tarmac with a new
    /// tyre; `puncture_worn` times more at condition 0 (by the square
    /// of what is worn), and times these on gravel, grass and mud.
    pub puncture_per_km: f32,
    pub puncture_worn: f32,
    pub rough: (f32, f32, f32),
    /// A slow puncture is flat in this many seconds: least, most.
    pub slow_s: (f32, f32),
    /// A flat: the corner sits `flat_drop` lower, the tyre has
    /// `flat_grip` of its grip and rolls with this resistance; rolled
    /// faster than `walk_speed` m/s it loses `flat_per_km` of its
    /// condition a kilometre, and at none the corner is on its drum.
    pub flat_drop: f32,
    pub flat_grip: f32,
    pub flat_rolling: f32,
    pub walk_speed: f32,
    pub flat_per_km: f32,
    /// A wheel struck by an edge harder than `knock_from` (its load in
    /// times what it carries at rest, by the sine of how far the edge
    /// leans from the ground, by the road speed in m/s) loses `knock_cost` of its condition for
    /// each one beyond, and may burst: for certain from `knock_burst`.
    pub knock_from: f32,
    pub knock_cost: f32,
    pub knock_burst: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Impacts {
    /// Nothing below this closing speed, km/h.
    pub least_kmh: f32,
    /// A frontal hit takes this much of the radiator's condition for
    /// each km/h above the least.
    pub radiator_per_kmh: f32,
    /// A headlamp may break from `lamp_from` km/h and does at
    /// `lamp_sure`.
    pub lamp_from: f32,
    pub lamp_sure: f32,
    /// Above `engine_from` km/h the engine loses `engine_per_kmh` of
    /// its condition for each km/h beyond.
    pub engine_from: f32,
    pub engine_per_kmh: f32,
    /// A blow to the underside holes something this often: the sump
    /// (`oil_leak_lps`) or, as often, a tank (`fuel_leak_lps`, down to
    /// `fuel_leak_to` of the tank).
    pub under_chance: f32,
    pub oil_leak_lps: f32,
    pub fuel_leak_lps: f32,
    pub fuel_leak_to: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FuelWear {
    /// The last litres of a tank: on a slope steeper than `surge_slope`
    /// degrees the pick-up draws air for `surge_off_s` of every
    /// `surge_off_s + surge_on_s` seconds.
    pub reserve_l: f32,
    pub surge_slope: f32,
    pub surge_off_s: f32,
    pub surge_on_s: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Repairs {
    /// The engine kit: the item, the tools, seconds, what it gives back
    /// and up to where, and how cool the engine must be. The panel the
    /// condition is read under (the hood) must stand open for it.
    pub engine_item: String,
    pub engine_tools: Vec<String>,
    pub engine_s: f32,
    pub engine_restores: f32,
    pub engine_ceiling: f32,
    pub engine_cool_c: f32,
    /// The patches: the item, seconds, and the least condition a tyre
    /// can be patched at.
    pub tyre_item: String,
    pub tyre_s: f32,
    pub tyre_least: f32,
}

/// Where the words for a condition change: Good from `good`, Worn from
/// `worn`, Poor above nothing, Failed at nothing.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Words {
    pub good: f32,
    pub worn: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WearDef {
    /// Every wear rate is multiplied by this.
    pub wear_scale: f32,
    /// What a new vehicle's chances are drawn from.
    pub seed: u64,
    pub heat: Heat,
    pub oil: Oil,
    pub engine: EngineWear,
    pub plugs: Plugs,
    pub choke: Choke,
    pub battery: BatteryWear,
    pub radiator: RadiatorWear,
    pub tyres: TyreWear,
    pub impacts: Impacts,
    pub fuel: FuelWear,
    pub repairs: Repairs,
    pub words: Words,
}

impl WearDef {
    /// What is wrong with the numbers, if anything.
    pub fn check(&self) -> Result<(), String> {
        let (heat, tyres, battery) = (&self.heat, &self.tyres, &self.battery);
        let ordered = heat.restart_c < heat.boil_c
            && heat.boil_c < heat.stop_c
            && heat.cold_c < heat.warm_c
            && self.engine.dead_below < self.engine.low_at
            && self.plugs.weak_below < self.plugs.misfire_from
            && self.radiator.leak_at < self.radiator.leak_from
            && tyres.tread_gone < tyres.tread_from
            && tyres.slow_s.0 <= tyres.slow_s.1
            && tyres.knock_from < tyres.knock_burst
            && self.impacts.lamp_from < self.impacts.lamp_sure
            && self.words.worn < self.words.good;
        if !ordered {
            return Err("wear: thresholds are out of order".to_owned());
        }
        let positive = self.wear_scale >= 0.0
            && heat.ram_speed > 0.0
            && heat.seize_s > 0.0
            && self.oil.burn_rpm > 0.0
            && self.oil.dry_s > 0.0
            && self.choke.stumble_s > 0.0
            && self.engine.idle_wander_s > 0.0
            && (0.0..1.0).contains(&battery.click_below)
            && self.fuel.surge_off_s + self.fuel.surge_on_s > 0.0
            && self.repairs.engine_s > 0.0
            && self.repairs.tyre_s > 0.0;
        if !positive {
            return Err("wear: times and speeds are above zero".to_owned());
        }
        Ok(())
    }
}
