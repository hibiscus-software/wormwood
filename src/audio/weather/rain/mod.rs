/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Rain sound, driven by the rain that is drawn (`weather::precipitation`)
//! and the water it leaves (`weather::wetness`).
//!
//! - **Ladder.** Five loops from drizzle to downpour (R01 to R05), all
//!   playing, crossfaded with equal power by the rain rate on a
//!   logarithmic scale. Their gains rise up the ladder
//!   (`audio_levels.ron`). They were recorded on grass, and are the sound
//!   of rain on the grass round the listener.
//! - **Surfaces.** What the rain falls on within a few metres is read from
//!   the ground map and the puddle map: grass, bare soil, standing water.
//!   Bare soil brings in R06 (dull, low) and takes the grass down; water
//!   brings in R07 (bright plinks) as the puddles fill. All three play
//!   from the ground under the listener, a little upwind, where the
//!   slanting rain comes from, so they fall away with height.
//! - **Near and far.** Single drops (R11) land round the listener in the
//!   first drops and light rain, each at its own place; heavier rain
//!   covers them. The distant wash (R08) is the rain on the land around,
//!   a bed without direction under the close layers.
//! - **Shelter.** Under a roof ([`Shelter`]) the close layers drop to what
//!   comes in from the sides, the rain heard from under cover (R10) takes
//!   their place, and no drops land near. The wash stays.
//! - **After the rain.** While the surfaces still carry their film of
//!   water, it drips (R12), and single drops fall into the puddles that
//!   are left (R13). Both fade as the film dries.
//!
//! The rate is smoothed and every gain moves a little each frame, so
//! nothing jumps.

mod shelter;

use bevy::prelude::*;
use bevy_seedling::prelude::*;

use crate::{
    audio::engine::{
        self, Sound, SoundBank, Take, UsedSounds, WeatherBeds, WeatherSpatial, amplitude,
        set_volume, spatial_node,
    },
    render::MainCamera,
    weather::precipitation::{Rain, intensity::TRACE_RATE},
    world::{
        terrain::{
            Heightmap,
            ground::{GroundMap, PuddleMap, SurfaceWater},
        },
        wind::{Wind, WindSystems},
    },
};

pub use shelter::{CabCover, Shelter};

const RAIN: &str = "weather/rain";

/// The ladder: each sound and the rain rate (mm/h) it stands for.
pub(super) const LADDER: [(Sound, f32); 5] = [
    (Sound::new(RAIN, "R01"), 0.3),
    (Sound::new(RAIN, "R02"), 1.5),
    (Sound::new(RAIN, "R03"), 5.0),
    (Sound::new(RAIN, "R04"), 18.0),
    (Sound::new(RAIN, "R05"), 55.0),
];
const SOIL: Sound = Sound::new(RAIN, "R06");
const PUDDLES: Sound = Sound::new(RAIN, "R07");
const WASH: Sound = Sound::new(RAIN, "R08");
const SHELTERED: Sound = Sound::new(RAIN, "R10");
const DROP: Sound = Sound::new(RAIN, "R11");
const DRIPPING: Sound = Sound::new(RAIN, "R12");
const DRIP: Sound = Sound::new(RAIN, "R13");

/// Smoothing of the rain rate, seconds.
const RATE_SMOOTHING: f32 = 1.5;
/// Smoothing of the surroundings as the listener walks, seconds, and how
/// often they are read.
const SURROUNDINGS_SMOOTHING: f32 = 1.0;
const SURROUNDINGS_PERIOD: f32 = 0.25;
/// Radius of the ground whose rain is heard as the close layers, metres.
const NEAR_RADIUS: f32 = 6.0;
/// The rate at which the surface loops were recorded (moderate rain), and
/// how their level follows the rate: amplitude as rate to this power,
/// which is the ladder's climb (14 dB from 0.3 to 55 mm/h).
const SURFACE_RATE: f32 = 5.0;
const LEVEL_EXPONENT: f32 = 0.32;
/// The share of the ladder that is rain on everything, heard whatever the
/// ground is; the rest is its grass.
const LADDER_BODY: f32 = 0.35;
/// Puddles are heard beyond their share of the ground: a third of it
/// under water is all the plinking there is.
const PUDDLE_SHARE_FULL: f32 = 0.33;
/// The share of the close rain's power that still reaches a listener
/// well under a roof.
const UNDER_ROOF: f32 = 0.15;
/// Eye height: the ground emitter is at full level here.
const GROUND_REFERENCE_METRES: f32 = 1.7;
/// How far upwind the ground emitter sits, metres per m/s of wind, and
/// the furthest.
const UPWIND_PER_SPEED: f32 = 0.25;
const UPWIND_MAX: f32 = 2.0;
/// Single drops: how many land in a second in drizzle and in steady light
/// rain, and the nearest and furthest they land, metres.
const DROPS_SPARSE: f32 = 1.5;
const DROPS_FULL: f32 = 6.0;
const DROP_DISTANCE: (f32, f32) = (0.7, 4.5);
/// The nearest a drop lands to a listener under a roof.
const DROP_BEYOND_ROOF: f32 = 2.8;
/// Drips into puddles after the rain: how many in a second with the film
/// whole and water all round, and how far off they are heard.
const DRIPS_FULL: f32 = 0.5;
const DRIP_DISTANCE: (f32, f32) = (1.0, 8.0);

/// One continuous layer and the sound it plays.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Layer {
    Ladder(usize),
    Soil,
    Puddles,
    Wash,
    Sheltered,
    Dripping,
}

impl Layer {
    fn sound(self) -> Sound {
        match self {
            Self::Ladder(rung) => LADDER[rung].0,
            Self::Soil => SOIL,
            Self::Puddles => PUDDLES,
            Self::Wash => WASH,
            Self::Sheltered => SHELTERED,
            Self::Dripping => DRIPPING,
        }
    }

    /// The close layers play from the ground; the rest are beds.
    fn on_ground(self) -> bool {
        matches!(self, Self::Ladder(_) | Self::Soil | Self::Puddles)
    }
}

/// The emitter on the ground under the listener.
#[derive(Component, Clone, Copy, Debug)]
struct OnGround;

/// What the rain falls on round the listener: shares of the ground, which
/// sum to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surroundings {
    pub grass: f32,
    pub soil: f32,
    pub water: f32,
}

impl Default for Surroundings {
    fn default() -> Self {
        Self {
            grass: 1.0,
            soil: 0.0,
            water: 0.0,
        }
    }
}

impl Surroundings {
    /// From the grass cover (0 to 1) and the share under water.
    fn of(cover: f32, water: f32) -> Self {
        let water = water.clamp(0.0, 1.0);
        let grass = cover.clamp(0.0, 1.0) * (1.0 - water);
        Self {
            grass,
            soil: 1.0 - water - grass,
            water,
        }
    }
}

/// The gain of every continuous layer (before its own playback gain).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Mix {
    ladder: [f32; LADDER.len()],
    soil: f32,
    puddles: f32,
    wash: f32,
    sheltered: f32,
    dripping: f32,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Weights of the ladder's rungs for a rain rate, mm/h: equal-power
/// between the two rungs around it on a log scale, fading to silence as
/// the rain thins to nothing.
pub fn ladder_weights(rate: f32) -> [f32; LADDER.len()] {
    engine::ladder_weights(LADDER.map(|(_, rung)| rung), TRACE_RATE, rate)
}

/// The level of a loop recorded in moderate rain, at another rate.
pub(in crate::audio::weather) fn surface_level(rate: f32) -> f32 {
    let last = LADDER[LADDER.len() - 1].1;
    smoothstep(TRACE_RATE, LADDER[0].1, rate) * (rate.min(last) / SURFACE_RATE).powf(LEVEL_EXPONENT)
}

/// How much the rain has stopped, 0 (raining) to 1.
fn after_rain(rate: f32) -> f32 {
    1.0 - smoothstep(2.0 * TRACE_RATE, 0.8, rate)
}

/// The layers' gains for a rain rate (mm/h), the ground around, the cover
/// overhead (0 to 1) and the film of water on the surfaces (0 to 1).
fn mix(rate: f32, around: Surroundings, cover: f32, film: f32) -> Mix {
    let cover = cover.clamp(0.0, 1.0);
    // Powers add: what the roof takes from the close rain, the sheltered
    // loop gives back.
    let open = (1.0 - (1.0 - UNDER_ROOF) * cover).sqrt();
    let level = surface_level(rate);
    let grass = (LADDER_BODY + (1.0 - LADDER_BODY) * around.grass).sqrt();
    Mix {
        ladder: ladder_weights(rate).map(|weight| weight * open * grass),
        soil: level * open * ((1.0 - LADDER_BODY) * around.soil).sqrt(),
        puddles: level * open * (around.water / PUDDLE_SHARE_FULL).min(1.0).sqrt(),
        wash: smoothstep(0.2, 2.5, rate) * (rate / SURFACE_RATE).powf(0.25).min(1.8),
        sheltered: level * ((1.0 - UNDER_ROOF) * cover).sqrt(),
        dripping: film.clamp(0.0, 1.0) * after_rain(rate) * (0.6 + 0.4 * cover),
    }
}

/// Single drops landing in a second round a listener in the open.
fn drops_per_second(rate: f32) -> f32 {
    smoothstep(TRACE_RATE, 0.15, rate)
        * (DROPS_SPARSE + (DROPS_FULL - DROPS_SPARSE) * smoothstep(0.1, 2.5, rate))
        * (1.0 - smoothstep(6.0, 20.0, rate))
}

/// What the rain sound follows from frame to frame.
#[derive(Resource, Debug)]
pub struct RainEar {
    /// Smoothed rain rate, mm/h.
    pub rate: f32,
    /// The ground round the listener, smoothed.
    pub around: Surroundings,
    target: Surroundings,
    since_read: f32,
    /// Seconds to the next single drop and the next drip.
    next_drop: f32,
    next_drip: f32,
    drops: Vec<Take>,
    drips: Vec<Take>,
    rng: u64,
}

impl RainEar {
    /// Uniform in [0, 1).
    fn random(&mut self) -> f32 {
        // xorshift64
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    /// An exponential wait with the given mean, seconds.
    fn wait(&mut self, mean: f32) -> f32 {
        -mean * (1.0 - self.random()).max(1e-6).ln()
    }
}

pub(super) fn build(app: &mut App) {
    let mut used = app.world_mut().resource_mut::<UsedSounds>();
    used.0.extend(LADDER.map(|(sound, _)| sound));
    used.0
        .extend([SOIL, PUDDLES, WASH, SHELTERED, DROP, DRIPPING, DRIP]);
    app.init_resource::<Shelter>()
        .init_resource::<CabCover>()
        .add_systems(Startup, start_layers)
        .add_systems(
            Update,
            (
                (shelter::probe, listen),
                (mix_layers, place_emitter, land_drops, drip_into_puddles),
            )
                .chain()
                .after(WindSystems),
        );
}

fn start_layers(mut commands: Commands, bank: Res<SoundBank>, assets: Res<AssetServer>) {
    let _span = crate::core::profile::span("audio::weather::rain::start_layers");
    let layers = (0..LADDER.len()).map(Layer::Ladder).chain([
        Layer::Soil,
        Layer::Puddles,
        Layer::Wash,
        Layer::Sheltered,
        Layer::Dripping,
    ]);
    for layer in layers {
        let Some(sample) = bank.looped(&assets, layer.sound()) else {
            continue;
        };
        let silent = VolumeNode {
            volume: Volume::SILENT,
            ..default()
        };
        if layer.on_ground() {
            let mut spatial = spatial_node();
            spatial.distance_attenuation.reference_distance = GROUND_REFERENCE_METRES;
            // Rain is all round: barely panned, and its stereo kept.
            spatial.panning_threshold = 0.2;
            spatial.downmix = false;
            commands.spawn((
                layer,
                OnGround,
                Transform::default(),
                WeatherSpatial,
                SamplePlayer::new(sample).looping(),
                sample_effects![silent, spatial],
            ));
        } else {
            commands.spawn((
                layer,
                WeatherBeds,
                SamplePlayer::new(sample).looping(),
                sample_effects![silent],
            ));
        }
    }
    commands.insert_resource(RainEar {
        rate: 0.0,
        around: Surroundings::default(),
        target: Surroundings::default(),
        since_read: SURROUNDINGS_PERIOD,
        next_drop: 0.0,
        next_drip: 0.0,
        drops: bank.takes(&assets, DROP),
        drips: bank.takes(&assets, DRIP),
        rng: 0x2545_f491_4f6c_dd1d,
    });
}

/// Follows the rain rate and the ground round the listener.
fn listen(
    time: Res<Time>,
    rain: Res<Rain>,
    water: Res<SurfaceWater>,
    (map, puddles): (Option<Res<GroundMap>>, Option<Res<PuddleMap>>),
    camera: Query<&GlobalTransform, With<MainCamera>>,
    ear: Option<ResMut<RainEar>>,
) {
    let (Some(mut ear), Ok(camera)) = (ear, camera.single()) else {
        return;
    };
    let dt = time.delta_secs();
    let follow = |seconds: f32| 1.0 - (-dt / seconds).exp();
    ear.rate += (rain.rate - ear.rate) * follow(RATE_SMOOTHING);

    ear.since_read += dt;
    if ear.since_read >= SURROUNDINGS_PERIOD {
        ear.since_read = 0.0;
        let at = camera.translation().xz();
        let cover = map.map_or(1.0, |map| {
            let around = [Vec2::ZERO, Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y];
            around
                .iter()
                .map(|offset| {
                    let p = at + *offset * (0.6 * NEAR_RADIUS);
                    map.cell_at(p.x, p.y).coverage
                })
                .sum::<f32>()
                / around.len() as f32
        });
        let wet = puddles.map_or(0.0, |puddles| {
            puddles.water_share(at.x, at.y, NEAR_RADIUS, water.puddles)
        });
        ear.target = Surroundings::of(cover, wet);
    }
    let k = follow(SURROUNDINGS_SMOOTHING);
    let (around, target) = (ear.around, ear.target);
    ear.around = Surroundings {
        grass: around.grass + (target.grass - around.grass) * k,
        soil: around.soil + (target.soil - around.soil) * k,
        water: around.water + (target.water - around.water) * k,
    };
}

/// Sets each layer's gain.
fn mix_layers(
    ear: Option<Res<RainEar>>,
    shelter: Res<Shelter>,
    water: Res<SurfaceWater>,
    bank: Res<SoundBank>,
    layers: Query<(&Layer, &SampleEffects)>,
    mut volumes: Query<&mut VolumeNode>,
) {
    let Some(ear) = ear else {
        return;
    };
    let mix = mix(ear.rate, ear.around, shelter.cover, water.film);
    for (layer, effects) in &layers {
        let weight = match *layer {
            Layer::Ladder(rung) => mix.ladder[rung],
            Layer::Soil => mix.soil,
            Layer::Puddles => mix.puddles,
            Layer::Wash => mix.wash,
            Layer::Sheltered => mix.sheltered,
            Layer::Dripping => mix.dripping,
        };
        let volume = amplitude(weight * bank.gain(layer.sound()).amp());
        set_volume(&mut volumes, effects, volume);
    }
}

/// The height of the ground at a point, or eye height below the listener
/// where there is no terrain.
fn ground_height(heightmap: Option<&Heightmap>, eye: Vec3, at: Vec2) -> f32 {
    heightmap.map_or(eye.y - GROUND_REFERENCE_METRES, |map| {
        map.height_at(at.x, at.y)
    })
}

/// Keeps the close layers on the ground under the listener, towards the
/// wind: slanting rain comes from there.
fn place_emitter(
    wind: Res<Wind>,
    heightmap: Option<Res<Heightmap>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut emitters: Query<&mut Transform, With<OnGround>>,
) {
    let Ok(camera) = camera.single() else {
        return;
    };
    let eye = camera.translation();
    let at = eye.xz() - wind.direction * (wind.speed * UPWIND_PER_SPEED).min(UPWIND_MAX);
    let ground = ground_height(heightmap.as_deref(), eye, at);
    for mut transform in &mut emitters {
        transform.translation = Vec3::new(at.x, ground, at.y);
    }
}

/// Plays one take of a one-shot at a place, a little varied in pitch.
fn play_at(commands: &mut Commands, take: &Take, at: Vec3, volume: Volume, speed: f32) {
    commands.spawn((
        Transform::from_translation(at),
        WeatherSpatial,
        SamplePlayer::new(take.sample.clone()).with_volume(volume),
        PlaybackSettings::default().with_speed(f64::from(speed)),
        sample_effects![VolumeNode::default(), spatial_node()],
    ));
}

/// Single drops landing round the listener in light rain.
fn land_drops(
    mut commands: Commands,
    time: Res<Time>,
    shelter: Res<Shelter>,
    bank: Res<SoundBank>,
    heightmap: Option<Res<Heightmap>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    ear: Option<ResMut<RainEar>>,
) {
    let (Some(mut ear), Ok(camera)) = (ear, camera.single()) else {
        return;
    };
    let frequency = drops_per_second(ear.rate);
    if frequency <= 0.0 || ear.drops.is_empty() {
        ear.next_drop = 0.0;
        return;
    }
    ear.next_drop -= time.delta_secs();
    if ear.next_drop > 0.0 {
        return;
    }
    ear.next_drop = ear.wait(1.0 / frequency);
    let eye = camera.translation();
    // Under a roof they land beyond its edge.
    let nearest = DROP_DISTANCE.0 + (DROP_BEYOND_ROOF - DROP_DISTANCE.0) * shelter.cover;
    let angle = ear.random() * std::f32::consts::TAU;
    let distance = nearest + (DROP_DISTANCE.1 - nearest) * ear.random().sqrt();
    let at = eye.xz() + Vec2::new(angle.cos(), angle.sin()) * distance;
    let at = Vec3::new(at.x, ground_height(heightmap.as_deref(), eye, at), at.y);
    let take = (ear.random() * ear.drops.len() as f32) as usize;
    let take = ear.drops[take.min(ear.drops.len() - 1)].clone();
    let level = 0.5 + 0.5 * ear.random();
    let speed = 0.9 + 0.2 * ear.random();
    let volume = amplitude(level * bank.gain(DROP).amp());
    play_at(&mut commands, &take, at, volume, speed);
}

/// Single drips into the puddles the rain has left, while the surfaces
/// are still wet.
fn drip_into_puddles(
    mut commands: Commands,
    time: Res<Time>,
    water: Res<SurfaceWater>,
    bank: Res<SoundBank>,
    (heightmap, puddles): (Option<Res<Heightmap>>, Option<Res<PuddleMap>>),
    camera: Query<&GlobalTransform, With<MainCamera>>,
    ear: Option<ResMut<RainEar>>,
) {
    let (Some(mut ear), Some(puddles), Ok(camera)) = (ear, puddles, camera.single()) else {
        return;
    };
    let frequency = DRIPS_FULL
        * water.film.clamp(0.0, 1.0)
        * after_rain(ear.rate)
        * (ear.around.water / PUDDLE_SHARE_FULL).min(1.0);
    if frequency <= 1e-3 || ear.drips.is_empty() {
        ear.next_drip = 0.0;
        return;
    }
    ear.next_drip -= time.delta_secs();
    if ear.next_drip > 0.0 {
        return;
    }
    ear.next_drip = ear.wait(1.0 / frequency);
    // Somewhere round the listener that is under water.
    let eye = camera.translation();
    let found = (0..12).find_map(|_| {
        let angle = ear.random() * std::f32::consts::TAU;
        let distance = DRIP_DISTANCE.0 + (DRIP_DISTANCE.1 - DRIP_DISTANCE.0) * ear.random().sqrt();
        let at = eye.xz() + Vec2::new(angle.cos(), angle.sin()) * distance;
        (puddles.bed_at(at.x, at.y) < water.puddles).then_some(at)
    });
    let Some(at) = found else {
        return;
    };
    let at = Vec3::new(at.x, ground_height(heightmap.as_deref(), eye, at), at.y);
    let take = (ear.random() * ear.drips.len() as f32) as usize;
    let take = ear.drips[take.min(ear.drips.len() - 1)].clone();
    let level = 0.45 + 0.55 * ear.random();
    let speed = 0.88 + 0.24 * ear.random();
    let volume = amplitude(level * bank.gain(DRIP).amp());
    play_at(&mut commands, &take, at, volume, speed);
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRASS: Surroundings = Surroundings {
        grass: 1.0,
        soil: 0.0,
        water: 0.0,
    };

    #[test]
    fn ladder_is_equal_power_and_continuous() {
        let mut previous = ladder_weights(0.0);
        assert!(previous.iter().all(|w| *w == 0.0));
        let mut rate = 0.001_f32;
        while rate < 120.0 {
            let weights = ladder_weights(rate);
            let power: f32 = weights.iter().map(|w| w * w).sum();
            if rate >= LADDER[0].1 {
                assert!((power - 1.0).abs() < 1e-4, "{rate}: {power}");
            }
            for (a, b) in weights.iter().zip(previous) {
                assert!((a - b).abs() < 0.03, "{rate}");
            }
            previous = weights;
            rate *= 1.01;
        }
        assert_eq!(ladder_weights(80.0)[4], 1.0);
        assert!((ladder_weights(5.0)[2] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn dry_air_is_silent() {
        let dry = mix(0.0, GRASS, 0.0, 0.0);
        assert_eq!(dry, Mix::default());
        assert_eq!(drops_per_second(0.0), 0.0);
        // Under a roof too.
        assert_eq!(mix(0.0, GRASS, 1.0, 0.0), Mix::default());
    }

    #[test]
    fn rain_gets_louder_with_its_rate() {
        let mut previous = 0.0;
        for rate in [0.1, 0.3, 1.0, 3.0, 10.0, 30.0, 55.0] {
            let level = surface_level(rate);
            assert!(level > previous, "{rate}: {level}");
            previous = level;
        }
        assert!((surface_level(SURFACE_RATE) - 1.0).abs() < 1e-5);
        assert_eq!(surface_level(55.0), surface_level(200.0));
        // Single drops are for light rain: a downpour covers them.
        assert!(drops_per_second(0.3) > 1.0);
        assert!(drops_per_second(2.5) > drops_per_second(0.3));
        assert_eq!(drops_per_second(30.0), 0.0);
    }

    #[test]
    fn surfaces_follow_the_ground() {
        let shares = Surroundings::of(0.7, 0.2);
        assert!((shares.grass + shares.soil + shares.water - 1.0).abs() < 1e-6);
        assert!((shares.grass - 0.56).abs() < 1e-6);

        let grass = mix(5.0, GRASS, 0.0, 1.0);
        assert_eq!((grass.soil, grass.puddles), (0.0, 0.0));
        assert!((grass.ladder[2] - 1.0).abs() < 1e-5);

        let bare = mix(5.0, Surroundings::of(0.0, 0.0), 0.0, 1.0);
        assert!(bare.soil > 0.7 && bare.ladder[2] < 0.65);
        // Grass and soil share out the same power.
        let power = bare.ladder[2].powi(2) + bare.soil.powi(2);
        assert!((power - 1.0).abs() < 1e-5, "{power}");

        let flooded = mix(5.0, Surroundings::of(1.0, 0.4), 0.0, 1.0);
        assert!((flooded.puddles - 1.0).abs() < 1e-5);
        let damp = mix(5.0, Surroundings::of(1.0, 0.05), 0.0, 1.0);
        assert!(damp.puddles > 0.2 && damp.puddles < flooded.puddles);
    }

    #[test]
    fn shelter_crossfades_with_equal_power() {
        for step in 0..=10 {
            let cover = step as f32 / 10.0;
            let mix = mix(5.0, GRASS, cover, 1.0);
            let power = mix.ladder[2].powi(2) + mix.sheltered.powi(2);
            assert!((power - 1.0).abs() < 1e-5, "{cover}: {power}");
        }
        let open = mix(5.0, GRASS, 0.0, 1.0);
        let under = mix(5.0, GRASS, 1.0, 1.0);
        assert_eq!(open.sheltered, 0.0);
        assert!(under.ladder[2] < 0.4 && under.sheltered > 0.9);
        // The rain on the land around is heard from under a roof as well.
        assert_eq!(open.wash, under.wash);
    }

    #[test]
    fn dripping_follows_the_rain_and_fades_as_it_dries() {
        // Not while it rains.
        assert_eq!(mix(5.0, GRASS, 0.0, 1.0).dripping, 0.0);
        let mut previous = f32::MAX;
        for film in [1.0, 0.7, 0.4, 0.1, 0.0] {
            let dripping = mix(0.0, GRASS, 0.0, film).dripping;
            assert!(dripping < previous, "{film}");
            previous = dripping;
        }
        assert_eq!(previous, 0.0);
    }
}
