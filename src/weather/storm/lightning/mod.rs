/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Lightning: when and where each storm cell flashes.
//!
//! A cell charges at a rate that follows its intensity and its electrical
//! activity (`cells::lifecycle::activity`) and flashes each time the
//! charge reaches a threshold drawn from an exponential distribution, so
//! flashes come as a Poisson process whose rate changes smoothly over the
//! cell's life. Most flashes stay in the cloud; a share that grows as the
//! cell matures reaches the ground. Every flash has a place in the world:
//! in-cloud ones in the tower or out along the anvil, ground strikes
//! under the rain.
//!
//! [`Lightning`] holds the flashes whose light is still there; [`bolt`]
//! draws the channels of those that reach the ground and [`light`] works
//! out what they light.

pub mod bolt;
pub mod flash;
pub mod light;

use std::collections::HashMap;

use bevy::prelude::*;

pub use flash::{Flash, FlashKind, Rolls};

use super::cells::{StormCell, StormCells};
use crate::{
    core::Settings,
    input::Actions,
    render::MainCamera,
    weather::{WeatherState, WeatherSystems},
    world::terrain::Heightmap,
};

/// Flashes per minute of a mature cell: of the weakest, and what the
/// strongest adds.
const FLASH_RATE: (f32, f32) = (1.5, 7.5);
/// Share of the flashes that reach the ground: as the cell starts to
/// flash, and at its most active.
const GROUND_SHARE: (f32, f32) = (0.08, 0.28);
/// In-cloud flashes run out along the anvil this often, once there is
/// one; the others stay within this share of the tower's radius.
const ANVIL_SHARE: f32 = 0.4;
const TOWER_REACH: f32 = 0.8;
/// Height of an in-cloud flash in the cloud's depth.
const CLOUD_HEIGHT: (f32, f32) = (0.35, 0.8);
/// Length of an in-cloud discharge, metres.
const CLOUD_REACH: (f32, f32) = (2_000.0, 9_000.0);
/// Ground strikes land within this many radii of the rain's middle.
const STRIKE_REACH: f32 = 1.25;
/// A ground flash's channel leaves the cloud base this far to the side of
/// where it strikes, as a share of the base's height.
const CHANNEL_LEAN: f32 = 0.45;
/// How far up into the cloud a ground flash's channel goes, in the
/// cloud's depth.
const CHANNEL_TOP: (f32, f32) = (0.4, 0.7);
/// How much stronger than the median the flashes of the strongest cell
/// are, and of the weakest.
const STRENGTH: (f32, f32) = (0.6, 1.4);
/// The frame the latest flash's light is given for, seconds.
const FRAME: f32 = 1.0 / 60.0;
/// The debug strike lands this far in front of the camera, metres.
const DEBUG_STRIKE: f32 = 900.0;
/// Speed of sound in the cool air under a storm, m/s.
pub const SPEED_OF_SOUND: f32 = 343.0;

/// The charge of one cell, in flashes.
#[derive(Clone, Copy, Debug)]
struct Charge {
    charge: f32,
    threshold: f32,
    count: u32,
}

/// The lightning of the storms.
#[derive(Resource, Clone, Debug, Default)]
pub struct Lightning {
    /// The flashes whose light is still there.
    pub flashes: Vec<Flash>,
    /// Each cell's charge, by the cell's seed.
    charges: HashMap<u32, Charge>,
    /// The latest flash, as it was at the player.
    pub last: Option<LastFlash>,
    /// No flashes of the cells' own, and those there are stay at this age
    /// (captures hold a flash at its brightest).
    pub held: Option<f32>,
}

/// A flash as it was at the player: its distance (metres), its bearing
/// (degrees clockwise from north), its strokes, the light of its
/// brightest frame at that distance through clear air (lux) and the
/// seconds since.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LastFlash {
    pub kind: FlashKind,
    pub distance: f32,
    pub bearing: f32,
    pub strokes: usize,
    pub lux: f32,
    pub seconds_ago: f32,
}

impl LastFlash {
    /// Seconds until its thunder arrives (negative: it has).
    pub fn thunder_in(&self) -> f32 {
        self.distance / SPEED_OF_SOUND - self.seconds_ago
    }
}

/// Flashes per minute of a cell now.
pub fn flash_rate(cell: &StormCell) -> f32 {
    (FLASH_RATE.0 + FLASH_RATE.1 * cell.intensity) * cell.activity()
}

/// Share of a cell's flashes that reach the ground now.
pub fn ground_share(cell: &StormCell) -> f32 {
    GROUND_SHARE.0 + (GROUND_SHARE.1 - GROUND_SHARE.0) * cell.activity()
}

/// The height of the ground at a place (0 without a terrain).
fn ground_at(heightmap: Option<&Heightmap>, at: Vec2) -> f32 {
    heightmap.map_or(0.0, |map| map.height_at(at.x, at.y))
}

/// A point of the unit disc.
fn disc(rolls: &mut Rolls) -> Vec2 {
    let angle = std::f32::consts::TAU * rolls.next();
    Vec2::from_angle(angle) * rolls.next().sqrt()
}

/// The `index`th flash of a cell.
pub fn flash_of(
    cell: &StormCell,
    index: u32,
    weather: &WeatherState,
    heightmap: Option<&Heightmap>,
) -> Flash {
    let seed = cell.seed ^ index.wrapping_mul(0x9E37_79B9).rotate_left(13);
    let mut rolls = Rolls::new(u64::from(seed) | (u64::from(index) << 32));
    let base = weather.cloud_base;
    let top = cell.top_now(weather.cloud_top.max(base + 1.0));
    let strength = STRENGTH.0 + (STRENGTH.1 - STRENGTH.0) * cell.intensity;
    if rolls.next() < ground_share(cell) {
        let strike = cell.rain_center() + disc(&mut rolls) * (STRIKE_REACH * cell.radius);
        let ground = strike.extend(ground_at(heightmap, strike)).xzy();
        let leave = strike + disc(&mut rolls) * (CHANNEL_LEAN * base);
        let source = Vec3::new(leave.x, ground_at(heightmap, leave) + base, leave.y);
        let reach = (top - base) * rolls.span(CHANNEL_TOP);
        Flash::ground(source, ground, reach, strength, seed)
    } else {
        let anvil = cell.anvil_presence() > 0.5 && rolls.next() < ANVIL_SHARE;
        let at = if anvil {
            let along = cell.position.lerp(cell.anvil_center(), 2.0 * rolls.next());
            along + disc(&mut rolls) * (0.4 * cell.anvil_width())
        } else {
            cell.position + disc(&mut rolls) * (TOWER_REACH * cell.radius)
        };
        let below = ground_at(heightmap, at);
        let height = if anvil {
            // In the anvil, under the top.
            top - (top - base) * 0.12 * (0.5 + rolls.next())
        } else {
            base + (top - base) * rolls.span(CLOUD_HEIGHT)
        };
        Flash::in_cloud(
            Vec3::new(at.x, below + height, at.y),
            Vec3::new(at.x, below, at.y),
            rolls.span(CLOUD_REACH),
            strength,
            seed,
        )
    }
}

impl Lightning {
    /// Charges a cell for `seconds` and returns how many flashes it owes.
    fn charge(&mut self, cell: &StormCell, seconds: f32) -> Vec<u32> {
        let entry = self.charges.entry(cell.seed).or_insert_with(|| Charge {
            charge: 0.0,
            threshold: threshold(cell.seed, 0),
            count: 0,
        });
        entry.charge += flash_rate(cell) / 60.0 * seconds;
        let mut due = Vec::new();
        // A long frame owes a few at most.
        while entry.charge >= entry.threshold && due.len() < 3 {
            entry.charge -= entry.threshold;
            due.push(entry.count);
            entry.count += 1;
            entry.threshold = threshold(cell.seed, entry.count);
        }
        due
    }

    /// Adds a flash and notes it as the latest, seen from `eye`.
    pub fn strike(&mut self, flash: Flash, eye: Vec3) {
        let to = (flash.source - eye).xz();
        let distance = flash.distance(eye);
        self.last = Some(LastFlash {
            kind: flash.kind,
            distance,
            strokes: flash.strokes.len(),
            lux: flash.candela_at(FRAME, FRAME) / distance.max(1.0).powi(2),
            bearing: to.x.atan2(-to.y).to_degrees().rem_euclid(360.0),
            seconds_ago: 0.0,
        });
        self.flashes.push(flash);
    }
}

/// The charge a cell's next flash takes: exponential with mean 1, so the
/// flashes are a Poisson process.
fn threshold(seed: u32, count: u32) -> f32 {
    let mut rolls = Rolls::new(u64::from(seed) ^ (u64::from(count) << 32) ^ 0x51A5);
    -(1.0 - rolls.next()).max(1e-6).ln()
}

/// A flash has begun (what the thunder is made from).
#[derive(Message, Clone, Debug)]
pub struct LightningFlash(pub Flash);

pub(super) fn build(app: &mut App) {
    app.init_resource::<Lightning>()
        .add_message::<LightningFlash>()
        .add_systems(
            Update,
            (age, schedule, strike_on_key)
                .chain()
                .after(super::cells::CellSystems)
                .in_set(WeatherSystems::Storm),
        );
    bolt::build(app);
    light::build(app);
}

fn eye(camera: &Query<&GlobalTransform, With<MainCamera>>) -> Vec3 {
    camera
        .single()
        .map_or(Vec3::ZERO, GlobalTransform::translation)
}

/// Ages the flashes and drops those whose light is gone.
fn age(time: Res<Time>, settings: Res<Settings>, mut lightning: ResMut<Lightning>) {
    let dt = time.delta_secs();
    if let Some(last) = &mut lightning.bypass_change_detection().last {
        last.seconds_ago += dt;
    }
    if lightning.flashes.is_empty() {
        return;
    }
    match lightning.held {
        Some(held) => {
            for flash in &mut lightning.flashes {
                flash.age = held;
            }
        }
        None => {
            for flash in &mut lightning.flashes {
                flash.age += dt;
            }
            // A softened flash is shown for longer.
            let window = light::Comfort::of(settings.graphics.lightning_flashes).window;
            lightning.flashes.retain(|flash| !flash.over(window));
        }
    }
}

/// Lets each cell flash when its charge is due.
fn schedule(
    time: Res<Time>,
    storms: Res<StormCells>,
    weather: Res<WeatherState>,
    heightmap: Option<Res<Heightmap>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut lightning: ResMut<Lightning>,
    mut begun: MessageWriter<LightningFlash>,
) {
    if lightning.held.is_some() {
        return;
    }
    if storms.cells.is_empty() {
        if !lightning.charges.is_empty() {
            lightning.charges.clear();
        }
        return;
    }
    let dt = time.delta_secs();
    let eye = eye(&camera);
    for cell in &storms.cells {
        if flash_rate(cell) <= 0.0 {
            continue;
        }
        for index in lightning.charge(cell, dt) {
            let flash = flash_of(cell, index, &weather, heightmap.as_deref());
            debug!(
                "lightning: {:?} {:.1} km away, {} strokes",
                flash.kind,
                flash.distance(eye) / 1000.0,
                flash.strokes.len()
            );
            begun.write(LightningFlash(flash.clone()));
            lightning.strike(flash, eye);
        }
    }
    // Forget the cells that are gone.
    if lightning.charges.len() > storms.cells.len() {
        lightning
            .charges
            .retain(|seed, _| storms.cells.iter().any(|cell| cell.seed == *seed));
    }
}

/// A ground flash in front of the camera, from the layer's base.
pub fn debug_strike(
    eye: Vec3,
    forward: Vec3,
    distance: f32,
    weather: &WeatherState,
    heightmap: Option<&Heightmap>,
    seed: u32,
) -> Flash {
    let ahead = forward.xz().try_normalize().unwrap_or(Vec2::NEG_Y);
    let strike = eye.xz() + ahead * distance;
    let mut rolls = Rolls::new(u64::from(seed) ^ 0xB017);
    let leave = strike + disc(&mut rolls) * (CHANNEL_LEAN * weather.cloud_base);
    Flash::ground(
        Vec3::new(
            leave.x,
            ground_at(heightmap, leave) + weather.cloud_base,
            leave.y,
        ),
        Vec3::new(strike.x, ground_at(heightmap, strike), strike.y),
        3_000.0,
        1.0,
        seed,
    )
}

/// The debug key: a ground strike in front of the camera.
fn strike_on_key(
    actions: Res<Actions>,
    weather: Res<WeatherState>,
    heightmap: Option<Res<Heightmap>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut count: Local<u32>,
    mut lightning: ResMut<Lightning>,
    mut begun: MessageWriter<LightningFlash>,
) {
    if !actions.strike_lightning {
        return;
    }
    let Ok(camera) = camera.single() else {
        return;
    };
    *count += 1;
    let flash = debug_strike(
        camera.translation(),
        camera.forward().as_vec3(),
        DEBUG_STRIKE,
        &weather,
        heightmap.as_deref(),
        0xF1A5 ^ count.wrapping_mul(0x9E37_79B9),
    );
    begun.write(LightningFlash(flash.clone()));
    lightning.strike(flash, camera.translation());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::WeatherPreset;

    fn mature(intensity: f32) -> (StormCell, WeatherState) {
        let weather = WeatherPreset::Thunderstorm.state();
        let mut storms = StormCells::default();
        storms.place(&weather, Vec2::ZERO, (0.0, 0.0), 0.5, intensity);
        (storms.cells[0], weather)
    }

    #[test]
    fn the_rate_follows_the_cell() {
        let (strong, weather) = mature(1.0);
        let (weak, _) = mature(0.45);
        assert!(flash_rate(&strong) > 1.5 * flash_rate(&weak));
        let mut storms = StormCells::default();
        storms.place(&weather, Vec2::ZERO, (0.0, 0.0), 0.1, 1.0);
        assert_eq!(flash_rate(&storms.cells[0]), 0.0);
        storms.place(&weather, Vec2::ZERO, (0.0, 0.0), 0.97, 1.0);
        assert_eq!(flash_rate(&storms.cells[1]), 0.0);
    }

    #[test]
    fn flashes_come_at_the_rate_and_not_evenly() {
        let (cell, _) = mature(1.0);
        let mut lightning = Lightning::default();
        let dt = 1.0 / 60.0;
        let mut times = Vec::new();
        for frame in 0..(60 * 60 * 20) {
            for _ in lightning.charge(&cell, dt) {
                times.push(frame as f32 * dt);
            }
        }
        // Twenty minutes at the cell's rate.
        let expected = flash_rate(&cell) * 20.0;
        let count = times.len() as f32;
        assert!(
            (count - expected).abs() < 0.25 * expected,
            "{count} of {expected}"
        );
        // A Poisson process: gaps spread about as wide as their mean.
        let gaps: Vec<f32> = times.windows(2).map(|w| w[1] - w[0]).collect();
        let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
        let variance = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f32>() / gaps.len() as f32;
        let spread = variance.sqrt() / mean;
        assert!((0.7..1.3).contains(&spread), "{spread}");
    }

    #[test]
    fn most_flashes_stay_in_the_cloud() {
        let (cell, weather) = mature(1.0);
        let n = 2000;
        let mut ground = 0;
        for index in 0..n {
            let flash = flash_of(&cell, index, &weather, None);
            let top = cell.top_now(weather.cloud_top);
            match flash.kind {
                FlashKind::Ground => {
                    ground += 1;
                    // Strikes land under the rain, from the cloud base.
                    assert_eq!(flash.ground.y, 0.0);
                    assert_eq!(flash.source.y, weather.cloud_base);
                    let from_rain = flash.ground.xz().distance(cell.rain_center());
                    assert!(from_rain <= STRIKE_REACH * cell.radius + 1.0);
                }
                FlashKind::InCloud => {
                    assert!(flash.source.y > weather.cloud_base && flash.source.y < top);
                }
            }
        }
        let share = ground as f32 / n as f32;
        assert!((share - ground_share(&cell)).abs() < 0.04, "{share}");
        assert!(share < 0.35);
        // The same flash every time, a different one each index.
        assert_eq!(
            flash_of(&cell, 5, &weather, None),
            flash_of(&cell, 5, &weather, None)
        );
        assert_ne!(
            flash_of(&cell, 5, &weather, None).source,
            flash_of(&cell, 6, &weather, None).source
        );
    }

    #[test]
    fn the_latest_flash_tells_when_its_thunder_comes() {
        let mut lightning = Lightning::default();
        let flash = debug_strike(
            Vec3::ZERO,
            Vec3::NEG_Z,
            3430.0,
            &WeatherPreset::Thunderstorm.state(),
            None,
            1,
        );
        lightning.strike(flash, Vec3::ZERO);
        let last = lightning.last.expect("just struck");
        assert_eq!(last.kind, FlashKind::Ground);
        // Tens of lux from a strike 3.4 km off: a full moon gives 0.2.
        assert!((1.0..200.0).contains(&last.lux), "{}", last.lux);
        assert!(
            (last.thunder_in() - 10.0).abs() < 0.05,
            "{}",
            last.thunder_in()
        );
        // Straight ahead is north.
        assert!(
            last.bearing < 20.0 || last.bearing > 340.0,
            "{}",
            last.bearing
        );
    }
}
