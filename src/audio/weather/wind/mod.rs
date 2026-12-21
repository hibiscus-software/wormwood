/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Wind sound, driven by the wind the grass shows (`world::wind`).
//!
//! - **Ladder.** Five loops from light air to gale (W01 to W05), all
//!   playing, crossfaded with equal power by the wind at the listener on a
//!   logarithmic speed scale. Their gains rise up the ladder
//!   (`audio_levels.ron`), so a rising wind gets louder as well as changing
//!   character. Below light air the ladder fades to silence.
//! - **Direction.** The ladder plays from an emitter a few metres upwind of
//!   the listener, so turning the head moves the wind across the ears. Its
//!   panning is kept gentle, because wind surrounds the listener.
//! - **Buffeting and howl.** W06 (buffeting at the ears, non-spatial) and
//!   W07 (whistle and moan, upwind) fade in only at high speed.
//! - **Grass.** G01 (light rustle) and G02 (grass in strong wind) play from
//!   the ground under the listener. They are scaled by the local wind and
//!   the grass cover around, and grow quieter with height above the ground.
//! - **Gust swells.** Each swell take (W08 light, W09 strong) has its
//!   loudest moment some seconds in. The next take of each is chosen ahead,
//!   and the gust field is probed upwind where a front will be that many
//!   seconds before it reaches the listener. When a front's excess over the
//!   mean wind crosses [`GUST_TRIGGER`] there, the swell starts at that spot
//!   and travels downwind with the front. It is loudest as the front
//!   reaches the listener, when the grass there leans hardest, and then
//!   passes on.
//!
//! The local speed is smoothed (fast for buffeting and grass, slower for
//! the ladder) and every gain moves a little each frame, so nothing jumps.

use bevy::prelude::*;
use bevy_seedling::prelude::*;

use crate::{
    audio::engine::{
        Sound, SoundBank, Take, UsedSounds, WeatherBeds, WeatherSpatial, amplitude, set_volume,
        spatial_node,
    },
    render::MainCamera,
    world::{
        terrain::{Heightmap, ground::GroundMap},
        wind::{GustField, Wind, WindSystems},
    },
};

const WIND: &str = "weather/wind";
const GRASS: &str = "weather/grass";

/// The ladder: each sound and the wind speed (m/s at 2 m) it stands for.
const LADDER: [(Sound, f32); 5] = [
    (Sound::new(WIND, "W01"), 1.0),
    (Sound::new(WIND, "W02"), 2.5),
    (Sound::new(WIND, "W03"), 4.5),
    (Sound::new(WIND, "W04"), 7.5),
    (Sound::new(WIND, "W05"), 12.0),
];
const BUFFETING: Sound = Sound::new(WIND, "W06");
const HOWL: Sound = Sound::new(WIND, "W07");
const GUST_LIGHT: Sound = Sound::new(WIND, "W08");
const GUST_STRONG: Sound = Sound::new(WIND, "W09");
const RUSTLE: Sound = Sound::new(GRASS, "G01");
const RUSTLE_STRONG: Sound = Sound::new(GRASS, "G02");

/// Below this speed the air is calm and the ladder silent; it reaches
/// light air's level at the first rung.
const CALM: f32 = 0.25;
/// Smoothing of the local wind speed, seconds: the ladder, and the fast
/// layers (buffeting, grass).
const LADDER_SMOOTHING: f32 = 1.2;
const FAST_SMOOTHING: f32 = 0.25;
/// How far upwind the wind emitter sits, metres, and how hard it pans.
const UPWIND_METRES: f32 = 4.0;
const WIND_PANNING: f32 = 0.35;
/// Eye height over the grass: the grass emitter is at full level here.
const GRASS_REFERENCE_METRES: f32 = 1.7;
/// Radius over which the grass cover around the listener is averaged.
const GRASS_RADIUS: f32 = 4.0;
/// Gusts: the excess over the mean that triggers a swell and re-arms the
/// trigger, the shortest time between swells, the excess or speed that
/// makes a gust strong, and the slowest wind that has audible gusts.
pub const GUST_TRIGGER: f32 = 0.4;
const GUST_REARM: f32 = 0.15;
const GUST_COOLDOWN: f32 = 2.5;
const GUST_STRONG_EXCESS: f32 = 0.8;
const GUST_STRONG_SPEED: f32 = 9.0;
const GUST_MIN_WIND: f32 = 1.2;
/// A swell is at its own level within this distance (it starts further).
const GUST_REFERENCE_METRES: f32 = 6.0;

/// One continuous layer and the sound it plays.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Layer {
    Ladder(usize),
    Buffeting,
    Howl,
    Rustle,
    RustleStrong,
}

impl Layer {
    fn sound(self) -> Sound {
        match self {
            Self::Ladder(rung) => LADDER[rung].0,
            Self::Buffeting => BUFFETING,
            Self::Howl => HOWL,
            Self::Rustle => RUSTLE,
            Self::RustleStrong => RUSTLE_STRONG,
        }
    }
}

/// Emitters carry their own transform; these mark where each sits.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Placement {
    /// Upwind of the listener.
    Upwind,
    /// The ground under the listener.
    Ground,
}

/// A gust swell, travelling with the wind.
#[derive(Component, Clone, Copy, Debug)]
struct Swell {
    velocity: Vec3,
}

/// What the wind sound follows from frame to frame.
#[derive(Resource, Debug)]
struct WindEar {
    /// Smoothed local speed (m/s): slow (ladder) and fast.
    slow: f32,
    fast: f32,
    /// Grass cover around the listener, 0 to 1.
    cover: f32,
    /// The gust trigger is armed (the probe has seen a lull).
    armed: bool,
    since_gust: f32,
    light: Swells,
    strong: Swells,
    rng: u64,
}

/// The takes of one swell sound and the one that plays next.
#[derive(Debug, Default)]
struct Swells {
    takes: Vec<Take>,
    next: usize,
}

impl Swells {
    fn next(&self) -> Option<&Take> {
        self.takes.get(self.next)
    }

    /// Moves to another take than the one just played.
    fn advance(&mut self, rng: &mut u64) {
        if self.takes.len() > 1 {
            // xorshift64
            *rng ^= *rng << 13;
            *rng ^= *rng >> 7;
            *rng ^= *rng << 17;
            let skip = 1 + (*rng % (self.takes.len() as u64 - 1)) as usize;
            self.next = (self.next + skip) % self.takes.len();
        }
    }
}

pub(super) fn build(app: &mut App) {
    let mut used = app.world_mut().resource_mut::<UsedSounds>();
    used.0.extend(LADDER.map(|(sound, _)| sound));
    used.0.extend([
        BUFFETING,
        HOWL,
        GUST_LIGHT,
        GUST_STRONG,
        RUSTLE,
        RUSTLE_STRONG,
    ]);
    app.add_systems(Startup, start_layers).add_systems(
        Update,
        (
            listen,
            (mix_layers, place_emitters, trigger_gusts, move_swells),
        )
            .chain()
            .after(WindSystems),
    );
}

fn start_layers(mut commands: Commands, bank: Res<SoundBank>, assets: Res<AssetServer>) {
    let layers = (0..LADDER.len()).map(Layer::Ladder).chain([
        Layer::Howl,
        Layer::Rustle,
        Layer::RustleStrong,
    ]);
    for layer in layers {
        let Some(sample) = bank.looped(&assets, layer.sound()) else {
            continue;
        };
        let (placement, reference, panning) = match layer {
            Layer::Rustle | Layer::RustleStrong => (Placement::Ground, GRASS_REFERENCE_METRES, 0.2),
            _ => (Placement::Upwind, UPWIND_METRES, WIND_PANNING),
        };
        let mut spatial = spatial_node();
        spatial.distance_attenuation.reference_distance = reference;
        spatial.panning_threshold = panning;
        // Keep stereo loops wide: each channel is placed on its own.
        spatial.downmix = false;
        commands.spawn((
            layer,
            placement,
            Transform::default(),
            WeatherSpatial,
            SamplePlayer::new(sample).looping(),
            sample_effects![
                VolumeNode {
                    volume: Volume::SILENT,
                    ..default()
                },
                spatial
            ],
        ));
    }
    if let Some(sample) = bank.looped(&assets, BUFFETING) {
        commands.spawn((
            Layer::Buffeting,
            WeatherBeds,
            SamplePlayer::new(sample).looping(),
            sample_effects![VolumeNode {
                volume: Volume::SILENT,
                ..default()
            }],
        ));
    }
    commands.insert_resource(WindEar {
        slow: 0.0,
        fast: 0.0,
        cover: 1.0,
        armed: false,
        since_gust: 0.0,
        light: Swells {
            takes: bank.takes(&assets, GUST_LIGHT),
            next: 0,
        },
        strong: Swells {
            takes: bank.takes(&assets, GUST_STRONG),
            next: 0,
        },
        rng: 0x9e37_79b9_7f4a_7c15,
    });
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Weights of the ladder's rungs for a wind speed: equal-power between the
/// two rungs around it on a log scale, fading to silence below light air.
pub fn ladder_weights(speed: f32) -> [f32; LADDER.len()] {
    let mut weights = [0.0; LADDER.len()];
    let first = LADDER[0].1;
    let last = LADDER[LADDER.len() - 1].1;
    if speed <= first {
        weights[0] = smoothstep(CALM, first, speed);
        return weights;
    }
    if speed >= last {
        weights[LADDER.len() - 1] = 1.0;
        return weights;
    }
    let rung = LADDER
        .windows(2)
        .position(|pair| speed < pair[1].1)
        .unwrap_or(LADDER.len() - 2);
    let (low, high) = (LADDER[rung].1.ln(), LADDER[rung + 1].1.ln());
    let t = ((speed.ln() - low) / (high - low)).clamp(0.0, 1.0);
    let angle = t * std::f32::consts::FRAC_PI_2;
    weights[rung] = angle.cos();
    weights[rung + 1] = angle.sin();
    weights
}

/// Follows the wind at the listener and the grass around it.
fn listen(
    time: Res<Time>,
    wind: Res<Wind>,
    field: Res<GustField>,
    map: Option<Res<GroundMap>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    ear: Option<ResMut<WindEar>>,
) {
    let (Some(mut ear), Ok(camera)) = (ear, camera.single()) else {
        return;
    };
    let dt = time.delta_secs();
    let at = camera.translation().xz();
    let local = wind.speed_at(&field, at);
    let follow = |value: f32, target: f32, seconds: f32| {
        value + (target - value) * (1.0 - (-dt / seconds).exp())
    };
    ear.slow = follow(ear.slow, local, LADDER_SMOOTHING);
    ear.fast = follow(ear.fast, local, FAST_SMOOTHING);
    if let Some(map) = map {
        let around = [Vec2::ZERO, Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y];
        let cover = around
            .iter()
            .map(|offset| {
                let p = at + *offset * GRASS_RADIUS;
                map.cell_at(p.x, p.y).coverage
            })
            .sum::<f32>()
            / around.len() as f32;
        ear.cover = follow(ear.cover, cover, 1.0);
    }
}

/// Sets each layer's gain from the wind at the listener.
fn mix_layers(
    ear: Option<Res<WindEar>>,
    bank: Res<SoundBank>,
    layers: Query<(&Layer, &SampleEffects)>,
    mut volumes: Query<&mut VolumeNode>,
) {
    let Some(ear) = ear else {
        return;
    };
    let ladder = ladder_weights(ear.slow);
    for (layer, effects) in &layers {
        let weight = match *layer {
            Layer::Ladder(rung) => ladder[rung],
            Layer::Buffeting => smoothstep(7.0, 14.0, ear.fast),
            Layer::Howl => smoothstep(9.0, 16.0, ear.slow),
            Layer::Rustle => {
                ear.cover
                    * smoothstep(0.4, 2.0, ear.fast)
                    * (1.0 - smoothstep(6.0, 10.0, ear.fast))
                    * (ear.fast / 3.0).clamp(0.3, 1.4).sqrt()
            }
            Layer::RustleStrong => {
                ear.cover * smoothstep(5.0, 10.0, ear.fast) * (ear.fast / 10.0).clamp(0.5, 1.3)
            }
        };
        let volume = amplitude(weight * bank.gain(layer.sound()).amp());
        set_volume(&mut volumes, effects, volume);
    }
}

/// Keeps the emitters upwind and on the ground under the listener.
fn place_emitters(
    wind: Res<Wind>,
    heightmap: Option<Res<Heightmap>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut emitters: Query<(&Placement, &mut Transform)>,
) {
    let Ok(camera) = camera.single() else {
        return;
    };
    let eye = camera.translation();
    let upwind = -wind.direction;
    let ground = heightmap.map_or(eye.y - GRASS_REFERENCE_METRES, |map| {
        map.height_at(eye.x, eye.z)
    });
    for (placement, mut transform) in &mut emitters {
        transform.translation = match placement {
            Placement::Upwind => eye + Vec3::new(upwind.x, 0.3, upwind.y) * UPWIND_METRES,
            Placement::Ground => Vec3::new(eye.x, ground, eye.z),
        };
    }
}

/// Starts a swell where a gust front is that many seconds of travel
/// upwind as the next take needs to reach its loudest moment.
fn trigger_gusts(
    mut commands: Commands,
    time: Res<Time>,
    wind: Res<Wind>,
    field: Res<GustField>,
    bank: Res<SoundBank>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    ear: Option<ResMut<WindEar>>,
) {
    let (Some(mut ear), Ok(camera)) = (ear, camera.single()) else {
        return;
    };
    ear.since_gust += time.delta_secs();
    if wind.speed < GUST_MIN_WIND {
        ear.armed = false;
        return;
    }
    let eye = camera.translation();
    // Where a front will be `lead` seconds before it reaches the listener,
    // and how strong it is there.
    let probe = |lead: f32| {
        let at = eye.xz() - wind.direction * wind.speed * lead;
        let gust = wind.speed_at(&field, at);
        (at, gust, gust / wind.speed - 1.0)
    };
    let light = ear.light.next().map(|take| probe(take.peak_seconds));
    let strong = ear.strong.next().map(|take| probe(take.peak_seconds));
    let lowest = [light, strong]
        .iter()
        .flatten()
        .map(|(_, _, excess)| *excess)
        .fold(f32::MAX, f32::min);
    if lowest < GUST_REARM {
        ear.armed = true;
    }
    if !ear.armed || ear.since_gust < GUST_COOLDOWN {
        return;
    }
    let is_strong = |(_, gust, excess): (Vec2, f32, f32)| {
        excess > GUST_TRIGGER && (excess > GUST_STRONG_EXCESS || gust > GUST_STRONG_SPEED)
    };
    let (sound, (at, _, excess)) = match (light, strong) {
        (_, Some(s)) if is_strong(s) => (GUST_STRONG, s),
        (Some(l), _) if l.2 > GUST_TRIGGER => (GUST_LIGHT, l),
        _ => return,
    };
    let ear = &mut *ear;
    let swells = if sound == GUST_STRONG {
        &mut ear.strong
    } else {
        &mut ear.light
    };
    let Some(take) = swells.next().cloned() else {
        return;
    };
    swells.advance(&mut ear.rng);
    ear.armed = false;
    ear.since_gust = 0.0;
    debug!(
        "wind: {} swell, gust +{:.0}% at {:.0} m, loudest in {:.1} s",
        sound.id,
        excess * 100.0,
        at.distance(eye.xz()),
        take.peak_seconds
    );
    // Louder for stronger gusts and stronger wind.
    let level = (excess / 0.6).clamp(0.5, 1.6) * (wind.speed / 4.0).clamp(0.4, 1.5).sqrt();
    let mut spatial = spatial_node();
    spatial.distance_attenuation.reference_distance = GUST_REFERENCE_METRES;
    spatial.panning_threshold = WIND_PANNING;
    spatial.downmix = false;
    commands.spawn((
        Swell {
            velocity: Vec3::new(wind.direction.x, 0.0, wind.direction.y) * wind.speed,
        },
        Transform::from_translation(Vec3::new(at.x, eye.y + 0.3, at.y)),
        WeatherSpatial,
        SamplePlayer::new(take.sample).with_volume(amplitude(level * bank.gain(sound).amp())),
        sample_effects![VolumeNode::default(), spatial],
    ));
}

/// Carries swells downwind with their gust fronts.
fn move_swells(time: Res<Time>, mut swells: Query<(&Swell, &mut Transform)>) {
    for (swell, mut transform) in &mut swells {
        transform.translation += swell.velocity * time.delta_secs();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ladder_is_equal_power_and_continuous() {
        let mut previous = ladder_weights(0.0);
        assert!(previous.iter().all(|w| *w == 0.0));
        for step in 1..2000 {
            let speed = step as f32 * 0.01;
            let weights = ladder_weights(speed);
            let power: f32 = weights.iter().map(|w| w * w).sum();
            if speed >= LADDER[0].1 {
                assert!((power - 1.0).abs() < 1e-4, "{speed}: {power}");
            }
            for (a, b) in weights.iter().zip(previous) {
                assert!((a - b).abs() < 0.02, "{speed}");
            }
            previous = weights;
        }
        assert_eq!(ladder_weights(20.0)[4], 1.0);
        assert!((ladder_weights(4.5)[2] - 1.0).abs() < 1e-4);
    }
}
