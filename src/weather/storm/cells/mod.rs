/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Storm cells: thunderstorms as things with a place, a size, a heading
//! and a life.
//!
//! The weather's `storm_energy` says how unstable the air over the
//! country is; it does not say where the storms are. While there is
//! energy, cells are born out of sight, upwind, and travel with the wind
//! of the middle levels. Some pass overhead, most pass by on one side and
//! are seen and heard from a distance. Each lives through the stages in
//! [`lifecycle`] and lays the rain, the gust front and the cold pool of
//! [`passage`] on the ground under it.
//!
//! Births are decided once per [`SLOT_SECONDS`] of the storms' own time
//! by a hash of the weather seed and the slot, so a seed gives the same
//! storms. A cell moves and ages in real seconds, like the cloud field it
//! stands in and the rain it drops, whatever the clock's speed; only the
//! energy it is born from follows the game clock.
//!
//! [`apply_passage`] writes what the cells do where the player stands
//! into [`WeatherState`] (wind, gustiness, temperature, humidity), so the
//! grass, the wind sound and the readouts follow without knowing about
//! storms, and into [`StormLocal`] (rain, the closed sky), which the
//! precipitation and the sky read.

pub mod lifecycle;
pub mod passage;

use bevy::prelude::*;

use crate::{
    input::Actions,
    render::MainCamera,
    weather::{
        WeatherState, WeatherSystems,
        simulation::{Field, WeatherControl, noise},
        wind::wind_aloft,
    },
    world::wind::{direction_from, from_of},
};
pub use lifecycle::Stage;
pub use passage::Passage;

/// Most cells alive at once (also the most the clouds draw).
pub const MAX_CELLS: usize = 6;
/// Births are rolled once per this many seconds.
const SLOT_SECONDS: f64 = 120.0;
/// Chance of a birth in a slot at full storm energy; it falls with the
/// energy to the power [`SPAWN_EXPONENT`], and there are none below
/// [`MIN_ENERGY`]. At full energy a cell is born about every ten minutes,
/// so three or four are alive at a time within sight.
const SPAWN_CHANCE: f32 = 0.19;
const SPAWN_EXPONENT: f32 = 1.5;
const MIN_ENERGY: f32 = 0.1;
/// A cell lives this long, seconds (25 to 50 minutes).
const LIFE: (f32, f32) = (1_500.0, 3_000.0);
/// The wind at this height steers the cells, metres; they move at this
/// share of it, within these speeds, m/s, and up to this angle off it.
const STEERING_HEIGHT: f32 = 3_000.0;
const STEERING_SHARE: f32 = 0.85;
const SPEED: (f32, f32) = (5.0, 18.0);
const HEADING_SPREAD_DEGREES: f32 = 15.0;
/// A cell is nearest the player at this phase of its life.
const NEAREST_PHASE: (f32, f32) = (0.42, 0.72);
/// Share of the cells whose track crosses the player (within
/// [`DIRECT_OFFSET`] metres); the others pass up to [`FAR_OFFSET`] to a
/// side.
const DIRECT_SHARE: f32 = 0.4;
const DIRECT_OFFSET: f32 = 1_500.0;
const FAR_OFFSET: (f32, f32) = (3_000.0, 16_000.0);
/// Radius of the rain core, metres, for the weakest and the strongest
/// cell, and the height of their tops above the ground.
const RADIUS: (f32, f32) = (1_800.0, 3_600.0);
const TOP: (f32, f32) = (6_500.0, 11_000.0);
/// Rain rate in the core, mm/h, the outflow's speed behind the gust front
/// at 2 m, m/s, and the temperature drop in the cold pool, °C: for the
/// weakest cell, and what the strongest adds.
const CORE_RATE: (f32, f32) = (20.0, 45.0);
const OUTFLOW_SPEED: (f32, f32) = (7.0, 9.0);
const COLD_POOL: (f32, f32) = (4.0, 5.0);
/// The anvil reaches this many core radii from its middle when it starts
/// and when it has spread, and is this much narrower across the wind.
const ANVIL_REACH: (f32, f32) = (1.3, 4.0);
const ANVIL_ASPECT: f32 = 0.7;
/// Squall gusts: the outflow adds this much gustiness at its peak.
const SQUALL_GUSTINESS: f32 = 0.6;
/// Humidity in the rain.
const RAIN_HUMIDITY: f32 = 0.96;
/// The summoned cell (debug key): how far upwind it starts, metres, and
/// at what phase.
const SUMMON_DISTANCE: f32 = 5_500.0;
const SUMMON_PHASE: f32 = 0.34;
/// Random streams of a cell's properties.
const STREAM: u64 = 0x5701;

/// One thunderstorm cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StormCell {
    /// The middle of the updraught on the ground, world XZ, metres.
    pub position: Vec2,
    /// Its travel, m/s, world XZ.
    pub velocity: Vec2,
    /// Seconds since it was born, and how long it lives.
    pub age: f32,
    pub life: f32,
    /// How strong it gets, 0 to 1.
    pub intensity: f32,
    /// Radius of the rain core, metres.
    pub radius: f32,
    /// Height of its top above the ground when grown, metres.
    pub top: f32,
    /// Seeds its look and its lightning.
    pub seed: u32,
}

impl StormCell {
    /// Where it is in its life, 0 to 1.
    pub fn phase(&self) -> f32 {
        (self.age / self.life.max(1.0)).clamp(0.0, 1.0)
    }

    pub fn stage(&self) -> Stage {
        Stage::of(self.phase())
    }

    /// Unit direction of travel.
    pub fn heading(&self) -> Vec2 {
        self.velocity.try_normalize().unwrap_or(Vec2::X)
    }

    pub fn development(&self) -> f32 {
        lifecycle::development(self.phase())
    }

    pub fn presence(&self) -> f32 {
        lifecycle::presence(self.phase())
    }

    pub fn anvil_presence(&self) -> f32 {
        lifecycle::anvil_presence(self.phase())
    }

    pub fn activity(&self) -> f32 {
        lifecycle::activity(self.phase())
    }

    pub fn outflow(&self) -> f32 {
        lifecycle::outflow(self.phase())
    }

    pub fn outflow_spread(&self) -> f32 {
        lifecycle::outflow_spread(self.phase())
    }

    pub fn cold_pool(&self) -> f32 {
        lifecycle::cold_pool(self.phase())
    }

    /// Rain rate in the core at full activity, mm/h.
    pub fn core_rate(&self) -> f32 {
        CORE_RATE.0 + CORE_RATE.1 * self.intensity
    }

    /// The outflow's speed behind the gust front at its strongest, m/s.
    pub fn outflow_speed(&self) -> f32 {
        OUTFLOW_SPEED.0 + OUTFLOW_SPEED.1 * self.intensity
    }

    /// The temperature drop in the cold pool at its coldest, °C.
    pub fn cold_pool_depth(&self) -> f32 {
        COLD_POOL.0 + COLD_POOL.1 * self.intensity
    }

    /// Height of the top now, over a cloud layer that tops out at
    /// `layer_top`, metres.
    pub fn top_now(&self, layer_top: f32) -> f32 {
        layer_top + (self.top - layer_top).max(0.0) * self.development()
    }

    /// The anvil's reach along the wind, metres.
    pub fn anvil_radius(&self) -> f32 {
        let spread = lifecycle::anvil_spread(self.phase());
        self.radius * (ANVIL_REACH.0 + (ANVIL_REACH.1 - ANVIL_REACH.0) * spread)
    }

    /// The anvil's middle: it spreads ahead of the cell, with the faster
    /// wind at its height.
    pub fn anvil_center(&self) -> Vec2 {
        let ahead = 0.5 * (self.anvil_radius() - ANVIL_REACH.0 * self.radius);
        self.position + self.heading() * ahead
    }

    /// The anvil's reach across the wind, metres.
    pub fn anvil_width(&self) -> f32 {
        self.anvil_radius() * ANVIL_ASPECT
    }

    /// Where a place lies in the anvil: 0 at its middle, 1 at its rim.
    pub fn anvil_distance(&self, at: Vec2) -> f32 {
        let rel = at - self.anvil_center();
        let heading = self.heading();
        let along = rel.dot(heading) / self.anvil_radius();
        let across = rel.dot(heading.perp()) / self.anvil_width();
        along.hypot(across)
    }

    /// The cell a slot gives birth to in the weather `weather`, somewhere
    /// that takes it past `around`.
    fn born(seed: u64, slot: i64, weather: &WeatherState, around: Vec2) -> Self {
        let roll = |stream: u64| noise::unit(seed, STREAM + stream, slot) as f32;
        let span = |range: (f32, f32), t: f32| range.0 + (range.1 - range.0) * t;
        let intensity = (weather.storm_energy * (0.45 + 0.55 * roll(1))).clamp(0.0, 1.0);
        let life = span(LIFE, roll(2));
        let steering = wind_aloft(weather, STEERING_HEIGHT);
        let speed = (steering.length() * STEERING_SHARE).clamp(SPEED.0, SPEED.1);
        let turn = (HEADING_SPREAD_DEGREES * (2.0 * roll(3) - 1.0)).to_radians();
        let heading = Vec2::from_angle(turn).rotate(steering.try_normalize().unwrap_or(Vec2::X));
        // Where it is nearest the player, and when.
        let side = if roll(4) < 0.5 { -1.0 } else { 1.0 };
        let offset = if roll(5) < DIRECT_SHARE {
            DIRECT_OFFSET * roll(6)
        } else {
            span(FAR_OFFSET, roll(6) * roll(6))
        };
        let nearest_at = span(NEAREST_PHASE, roll(7)) * life;
        let position = around - heading * (speed * nearest_at) + heading.perp() * (side * offset);
        Self {
            position,
            velocity: heading * speed,
            age: 0.0,
            life,
            intensity,
            radius: span(RADIUS, intensity) * (0.85 + 0.3 * roll(8)),
            top: span(TOP, intensity),
            seed: (noise::mix(seed ^ slot as u64) >> 32) as u32,
        }
    }

    /// Moves and ages the cell by `seconds`.
    fn advance(&mut self, seconds: f32) {
        self.age += seconds;
        self.position += self.velocity * seconds;
    }
}

/// The storm cells alive now.
#[derive(Resource, Clone, Debug, Default)]
pub struct StormCells {
    pub cells: Vec<StormCell>,
    /// Seconds the storms have run, and the last slot rolled.
    seconds: f64,
    slot: i64,
    started: bool,
    /// No births of their own (captures place their cells).
    pub held: bool,
}

impl StormCells {
    /// Rolls one slot: a birth if the energy and the seed say so.
    fn roll(&mut self, seed: u64, slot: i64, weather: &WeatherState, around: Vec2) -> bool {
        if self.cells.len() >= MAX_CELLS || weather.storm_energy < MIN_ENERGY {
            return false;
        }
        let chance = SPAWN_CHANCE * weather.storm_energy.powf(SPAWN_EXPONENT);
        if noise::unit(seed, STREAM, slot) as f32 >= chance {
            return false;
        }
        self.cells
            .push(StormCell::born(seed, slot, weather, around));
        true
    }

    /// The cells that would be alive had the weather been as it is for the
    /// last hour: a storm that is already there when the game starts in
    /// one.
    fn backfill(&mut self, seed: u64, weather: &WeatherState, around: Vec2) {
        let slots = (f64::from(LIFE.1) / SLOT_SECONDS) as i64;
        for back in (1..=slots).rev() {
            if self.roll(seed, -back, weather, around) {
                let age = (back as f64 * SLOT_SECONDS) as f32;
                let cell = self.cells.last_mut().expect("just born");
                cell.advance(age);
            }
        }
        self.cells.retain(|cell| cell.age < cell.life);
    }

    /// Puts a cell `along` metres short of its nearest point to `around`
    /// (negative: past it) and `across` metres to the right of its track,
    /// at a phase of its life.
    pub fn place(
        &mut self,
        weather: &WeatherState,
        around: Vec2,
        (along, across): (f32, f32),
        phase: f32,
        intensity: f32,
    ) {
        let mut energetic = *weather;
        energetic.storm_energy = 1.0;
        let mut cell = StormCell::born(0, self.cells.len() as i64, &energetic, around);
        let heading = cell.heading();
        cell.intensity = intensity.clamp(0.0, 1.0);
        cell.radius = RADIUS.0 + (RADIUS.1 - RADIUS.0) * cell.intensity;
        cell.top = TOP.0 + (TOP.1 - TOP.0) * cell.intensity;
        cell.age = phase.clamp(0.0, 1.0) * cell.life;
        cell.position = around - heading * along - heading.perp() * across;
        if self.cells.len() >= MAX_CELLS {
            self.cells.remove(0);
        }
        self.cells.push(cell);
    }

    /// The cell nearest to a place, and its distance, metres.
    pub fn nearest(&self, at: Vec2) -> Option<(&StormCell, f32)> {
        self.cells
            .iter()
            .map(|cell| (cell, cell.position.distance(at)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// What the storms do where the player stands.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Deref)]
pub struct StormLocal(pub Passage);

/// The systems that move the cells and write their passage.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CellSystems;

pub(in crate::weather) fn build(app: &mut App) {
    app.init_resource::<StormCells>()
        .init_resource::<StormLocal>()
        .add_systems(
            Update,
            (summon, spawn, advance, apply_passage)
                .chain()
                .in_set(CellSystems)
                .in_set(WeatherSystems::Storm),
        );
}

fn player(camera: &Query<&GlobalTransform, With<MainCamera>>) -> Vec2 {
    camera
        .single()
        .map_or(Vec2::ZERO, |camera| camera.translation().xz())
}

/// The debug key: a strong cell a few minutes upwind, coming straight
/// over.
fn summon(
    actions: Res<Actions>,
    weather: Res<WeatherState>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut storms: ResMut<StormCells>,
) {
    if !actions.summon_storm {
        return;
    }
    storms.place(
        &weather,
        player(&camera),
        (SUMMON_DISTANCE, 0.0),
        SUMMON_PHASE,
        0.9,
    );
    info!("storm: a cell {SUMMON_DISTANCE:.0} m upwind");
}

fn spawn(
    time: Res<Time>,
    weather: Res<WeatherState>,
    control: Res<WeatherControl>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut storms: ResMut<StormCells>,
) {
    if storms.held {
        return;
    }
    let around = player(&camera);
    if !storms.started {
        storms.started = true;
        storms.backfill(control.seed, &weather, around);
    }
    storms.seconds += f64::from(time.delta_secs());
    let now = (storms.seconds / SLOT_SECONDS).floor() as i64;
    // A long frame rolls the slots it skipped, a few at most.
    storms.slot = storms.slot.max(now - 4);
    while storms.slot < now {
        storms.slot += 1;
        let slot = storms.slot;
        if storms.roll(control.seed, slot, &weather, around) {
            let cell = storms.cells.last().expect("just born");
            info!(
                "storm: a cell is born {:.1} km away, intensity {:.2}, {:.0} min to live",
                cell.position.distance(around) / 1000.0,
                cell.intensity,
                cell.life / 60.0
            );
        }
    }
}

fn advance(time: Res<Time>, mut storms: ResMut<StormCells>) {
    if storms.cells.is_empty() {
        return;
    }
    let dt = time.delta_secs();
    for cell in &mut storms.cells {
        cell.advance(dt);
    }
    storms.cells.retain(|cell| cell.age < cell.life);
}

/// The weather at the player with the storms' passage in it: the wind
/// with the lull and the outflow, squall gusts, the cold pool and the
/// rain's humidity. Values forced in the weather panel are left alone.
pub fn with_passage(
    weather: &WeatherState,
    passage: &Passage,
    forced: impl Fn(Field) -> bool,
) -> WeatherState {
    let mut w = *weather;
    let wind = direction_from(w.wind_from) * w.wind_speed * (1.0 - passage.lull) + passage.outflow;
    let speed = wind.length();
    if !forced(Field::WindSpeed) {
        w.wind_speed = speed;
    }
    if !forced(Field::WindFrom) && speed > 0.05 {
        w.wind_from = from_of(wind);
    }
    if !forced(Field::Gustiness) {
        w.gustiness = (w.gustiness + SQUALL_GUSTINESS * passage.squall).min(1.0);
    }
    if !forced(Field::Temperature) {
        w.temperature += passage.cooling;
    }
    if !forced(Field::Humidity) {
        let rain = (passage.rain / CORE_RATE.0).min(1.0);
        w.humidity += (RAIN_HUMIDITY - w.humidity).max(0.0) * rain;
    }
    w
}

fn apply_passage(
    storms: Res<StormCells>,
    control: Res<WeatherControl>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut local: ResMut<StormLocal>,
    mut weather: ResMut<WeatherState>,
) {
    let passage = Passage::at(&storms.cells, player(&camera));
    local.set_if_neq(StormLocal(passage));
    if passage == Passage::default() {
        return;
    }
    let next = with_passage(&weather, &passage, |field| {
        control.overrides.get(field).is_some()
    });
    weather.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::WeatherPreset;

    fn storm_weather() -> WeatherState {
        WeatherPreset::Thunderstorm.state()
    }

    #[test]
    fn same_seed_same_storms() {
        let weather = storm_weather();
        let run = |seed: u64| {
            let mut storms = StormCells::default();
            for slot in 0..400 {
                storms.roll(seed, slot, &weather, Vec2::ZERO);
                storms.cells.iter_mut().for_each(|cell| cell.advance(120.0));
                storms.cells.retain(|cell| cell.age < cell.life);
            }
            storms.cells
        };
        assert_eq!(run(7), run(7));
        assert_ne!(run(7), run(8));
    }

    #[test]
    fn storms_need_energy() {
        let mut storms = StormCells::default();
        let calm = WeatherPreset::Overcast.state();
        let born = (0..2_000)
            .filter(|&slot| storms.roll(3, slot, &calm, Vec2::ZERO))
            .count();
        assert_eq!(born, 0);
        // At full energy about one slot in five gives a cell.
        let weather = storm_weather();
        let born = (0..2_000)
            .filter(|&slot| {
                storms.cells.clear();
                storms.roll(3, slot, &weather, Vec2::ZERO)
            })
            .count();
        assert!((300..470).contains(&born), "{born}");
        // Showers give a weak one now and then.
        let showers = WeatherPreset::Showers.state();
        let born = (0..2_000)
            .filter(|&slot| {
                storms.cells.clear();
                storms.roll(3, slot, &showers, Vec2::ZERO)
            })
            .count();
        assert!((20..120).contains(&born), "{born}");
    }

    #[test]
    fn cells_pass_the_player_in_their_prime() {
        let weather = storm_weather();
        let around = Vec2::new(120.0, -40.0);
        let (mut direct, mut count) = (0, 0);
        for slot in 0..500 {
            let mut cell = StormCell::born(11, slot, &weather, around);
            assert!(cell.intensity >= 0.45 && cell.intensity <= 1.0);
            assert!(cell.top > weather.cloud_top + 2_000.0);
            // Born out of the rain's reach.
            assert!(cell.position.distance(around) > 2.0 * cell.radius);
            let (mut nearest, mut phase) = (f32::MAX, 0.0);
            while cell.age < cell.life {
                let distance = cell.position.distance(around);
                if distance < nearest {
                    (nearest, phase) = (distance, cell.phase());
                }
                cell.advance(5.0);
            }
            assert!((0.4..0.74).contains(&phase), "{phase}");
            assert!(nearest < FAR_OFFSET.1 + 100.0);
            count += 1;
            direct += usize::from(nearest < cell.radius);
        }
        // A good share of them rain on the player.
        let share = direct as f32 / count as f32;
        assert!((0.3..0.6).contains(&share), "{share}");
    }

    #[test]
    fn the_start_has_its_storms() {
        let mut storms = StormCells::default();
        storms.backfill(5, &storm_weather(), Vec2::ZERO);
        assert!(!storms.cells.is_empty() && storms.cells.len() <= MAX_CELLS);
        assert!(storms.cells.iter().all(|cell| cell.age > 0.0));
        let mut none = StormCells::default();
        none.backfill(5, &WeatherPreset::Broken.state(), Vec2::ZERO);
        assert!(none.cells.is_empty());
    }

    #[test]
    fn a_placed_cell_is_where_it_was_put() {
        let mut storms = StormCells::default();
        let weather = storm_weather();
        storms.place(&weather, Vec2::ZERO, (8_000.0, 0.0), 0.5, 1.0);
        let cell = storms.cells[0];
        assert!((cell.position.length() - 8_000.0).abs() < 1.0);
        // Its track leads to the player.
        assert!(cell.heading().dot(-cell.position.normalize()) > 0.999);
        assert_eq!(cell.stage(), Stage::Mature);
        let (nearest, distance) = storms.nearest(Vec2::ZERO).unwrap();
        assert_eq!((*nearest, distance), (cell, cell.position.length()));
    }

    #[test]
    fn the_gust_front_turns_the_wind() {
        let mut weather = storm_weather();
        weather.wind_from = 270.0;
        weather.wind_speed = 4.0;
        // An outflow out of the north.
        let passage = Passage {
            outflow: Vec2::new(0.0, 14.0),
            squall: 1.0,
            cooling: -7.0,
            rain: 40.0,
            ..default()
        };
        let free = |_| false;
        let after = with_passage(&weather, &passage, free);
        assert!(after.wind_speed > 14.0);
        let turn = (after.wind_from - 360.0).abs().min(after.wind_from);
        assert!(turn < 20.0, "{}", after.wind_from);
        assert_eq!(after.temperature, weather.temperature - 7.0);
        assert!(after.gustiness > weather.gustiness || weather.gustiness == 1.0);
        assert!(after.humidity >= RAIN_HUMIDITY - 1e-6);
        // A forced value stays as it was forced.
        let held = with_passage(&weather, &passage, |field| field == Field::WindSpeed);
        assert_eq!(held.wind_speed, weather.wind_speed);
        // No storm, no change.
        assert_eq!(with_passage(&weather, &Passage::default(), free), weather);
    }
}
