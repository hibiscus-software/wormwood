/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Thunder: every lightning flash is heard after its sound has travelled
//! to the listener, as what thunder is at that distance.
//!
//! A flash becomes a few recordings ([`peal`]), each waiting for its
//! moment: distance over the speed of sound, less the silence at the
//! start of the take, so counting seconds from the flash gives the
//! distance. Close strikes are a tearing sizzle, a sharp crack and a long
//! roll; farther off a rolling boom; far away a low rumble. Those are
//! separate recordings made at those distances, crossfaded with equal
//! power on the logarithm of the distance, not one sample filtered. A
//! flash inside the cloud has no crack: overhead it is its own recording,
//! carried across the sky along the discharge. The far end of a long
//! discharge is heard later as a second, more distant rumble, so the
//! length of the thunder follows the length of the flash.
//!
//! While a peal is loud everything else is held down under it
//! ([`duck`]): the recordings peak at full scale already, so thunder is
//! made the loudest thing there is from below, without clipping.
//!
//! Level and tone follow the distance too ([`level`], [`cutoff`]). The
//! spatial node only pans and filters here: its own inverse-distance law
//! from 1 m suits a sound source the size of a bush, not a channel
//! kilometres long, so each recording is placed [`PLACED`] metres away in
//! the direction of the flash and given its level directly.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy_seedling::prelude::*;

use crate::{
    audio::engine::{
        Ducking, Sound, SoundBank, Take, UsedSounds, WeatherThunder, amplitude, spatial_node,
    },
    render::MainCamera,
    weather::{
        WeatherSystems,
        storm::{
            LightningFlash,
            lightning::{Flash, FlashKind, Rolls, SPEED_OF_SOUND},
        },
    },
};

const SIZZLE: Sound = Sound::new("weather/thunder", "T07");
const CRACK: Sound = Sound::new("weather/thunder", "T01");
const ROLL: Sound = Sound::new("weather/thunder", "T02");
const MID: Sound = Sound::new("weather/thunder", "T03");
const FAR: Sound = Sound::new("weather/thunder", "T04");
const VERY_FAR: Sound = Sound::new("weather/thunder", "T05");
const OVERHEAD: Sound = Sound::new("weather/thunder", "T06");

/// Distances (m) at which each recording of a ground flash plays alone,
/// nearest first; between two of them both play, crossfaded.
const GROUND_RUNGS: [(Sound, f32); 4] = [
    (CRACK, 300.0),
    (MID, 2_500.0),
    (FAR, 7_000.0),
    (VERY_FAR, 14_000.0),
];
/// The same for a flash inside the cloud.
const CLOUD_RUNGS: [(Sound, f32); 3] = [(OVERHEAD, 4_000.0), (FAR, 8_000.0), (VERY_FAR, 14_000.0)];
/// What the far end of a long discharge is heard as.
const TAIL_RUNGS: [(Sound, f32); 3] = [(MID, 2_500.0), (FAR, 7_000.0), (VERY_FAR, 14_000.0)];
/// Thunder is not heard beyond this, metres (15 miles on a still night;
/// refraction usually ends it sooner).
pub const AUDIBLE: f32 = 25_000.0;
/// The tearing sound of the channel itself is heard within these
/// distances, metres: at full level and gone.
const SIZZLE_REACH: (f32, f32) = (80.0, 350.0);
/// The roll starts this long after the crack reaches the listener,
/// seconds, and is this loud beside it.
const ROLL_AFTER: f32 = 0.35;
const ROLL_LEVEL: f32 = 0.7;
/// The boom that goes with the overhead recording of an in-cloud flash,
/// beside it.
const CLOUD_BOOM: f32 = 0.7;
/// A discharge at least this long (m) has a tail: its far end, taken to
/// be this share of its length farther away, at this level.
const TAIL_MIN_REACH: f32 = 1_500.0;
const TAIL_SHARE: f32 = 0.6;
const TAIL_LEVEL: f32 = 0.6;
/// Thunder is at its full level within [`LEVEL_NEAR`] metres and falls
/// with distance to the power [`LEVEL_FALL`] beyond. Outdoors it falls
/// with the distance itself (40 dB from 250 m to 25 km), more than a mix
/// can hold; this and the gains of the recordings keep the order and
/// about half the range in decibels, and the recordings do the rest (a
/// far rumble has no attack).
const LEVEL_NEAR: f32 = 300.0;
const LEVEL_FALL: f32 = 0.3;
/// Fewer return strokes make quieter thunder, down to this; three or
/// more are at the full level (which is as loud as the output goes).
const FEW_STROKES: f32 = 0.7;
/// The most the other sounds are held down under thunder, dB: under a
/// strike within [`LEVEL_NEAR`]. Two thirds of it are left at
/// [`DUCK_MID`] metres and none at [`DUCK_FAR`], where thunder is one
/// sound among the others.
const DUCK_DECIBELS: f32 = 12.0;
const DUCK_MID: f32 = 6_000.0;
const DUCK_FAR: f32 = 12_000.0;
/// The hold lets go with this time constant, seconds (a peal's own
/// decay), and is gone below this many dB.
const DUCK_RELEASE: f32 = 4.0;
const DUCK_GONE: f32 = 0.05;
/// Air absorption: thunder's highs are gone above this many hertz times
/// metres travelled (6 kHz at a kilometre), down to [`CUTOFF_FLOOR`] Hz.
const CUTOFF_REACH: f32 = 6.0e6;
const CUTOFF_FLOOR: f32 = 250.0;
const CUTOFF_OPEN: f32 = 20_480.0;
/// Every peal plays this much faster or slower, so no two are alike in
/// pitch and length.
const SPEED_SPREAD: f32 = 0.06;
/// Where a recording is placed, metres from the listener towards the
/// flash (the direction matters, the distance does not).
const PLACED: f32 = 100.0;
/// Panning of a strike nearby, and of thunder from far away, which
/// arrives from a wide part of the sky.
const PANNING: (f32, f32) = (0.6, 0.3);
const PANNING_FAR: f32 = 8_000.0;
/// Quieter than this, a recording is not played.
const SILENT: f32 = 0.003;

/// Seconds thunder takes to cover `distance` metres.
pub fn delay(distance: f32) -> f32 {
    distance.max(0.0) / SPEED_OF_SOUND
}

/// Level of thunder from `distance` metres, 1 nearby.
pub fn level(distance: f32) -> f32 {
    (LEVEL_NEAR / distance.max(LEVEL_NEAR)).powf(LEVEL_FALL)
}

/// How far the other sounds are held down under thunder from `distance`
/// metres as it arrives, dB.
pub fn duck(distance: f32) -> f32 {
    let left = 1.0
        - smoothstep(LEVEL_NEAR, DUCK_MID, distance) / 3.0
        - smoothstep(DUCK_MID, DUCK_FAR, distance) * 2.0 / 3.0;
    DUCK_DECIBELS * left.max(0.0)
}

/// Low-pass (Hz) the air between has put on thunder from `distance`.
pub fn cutoff(distance: f32) -> f32 {
    (CUTOFF_REACH / distance.max(1.0)).clamp(CUTOFF_FLOOR, CUTOFF_OPEN)
}

/// Weights of a ladder of recordings at a distance: the nearest alone
/// inside its rung, equal-power crossfades on the logarithm of the
/// distance between rungs, the farthest fading to nothing by
/// [`AUDIBLE`].
fn weights<const N: usize>(rungs: [(Sound, f32); N], distance: f32) -> [(Sound, f32); N] {
    let mut weights = rungs.map(|(sound, _)| (sound, 0.0));
    let (first, last) = (rungs[0].1, rungs[N - 1].1);
    if distance <= first {
        weights[0].1 = 1.0;
    } else if distance >= last {
        let t = ((distance - last) / (AUDIBLE - last)).clamp(0.0, 1.0);
        weights[N - 1].1 = (t * std::f32::consts::FRAC_PI_2).cos();
    } else {
        let rung = rungs
            .windows(2)
            .position(|pair| distance < pair[1].1)
            .unwrap_or(N - 2);
        let (near, far) = (rungs[rung].1.ln(), rungs[rung + 1].1.ln());
        let angle = (distance.ln() - near) / (far - near) * std::f32::consts::FRAC_PI_2;
        weights[rung].1 = angle.cos();
        weights[rung + 1].1 = angle.sin();
    }
    weights
}

/// One recording of a peal, before a take is chosen for it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    sound: Sound,
    /// Seconds after the flash at which its sound reaches the listener.
    arrives: f32,
    /// Amplitude, before the sound's own gain.
    level: f32,
    cutoff: f32,
    /// Where it comes from, and how that moves, world space.
    from: Vec3,
    drift: Vec3,
    /// Distance it is heard from, metres.
    distance: f32,
}

/// The recordings a flash is heard as from `ear`.
fn peal(flash: &Flash, ear: Vec3) -> Vec<Part> {
    let distance = flash.distance(ear);
    if distance >= AUDIBLE {
        return Vec::new();
    }
    let mut rolls = Rolls::new(u64::from(flash.seed) ^ 0x7417_DE12);
    let strokes = (flash.strokes.len() as f32 / 3.0)
        .powf(0.25)
        .clamp(FEW_STROKES, 1.0);
    let loudness = level(distance) * strokes;
    let from = flash.nearest(ear);
    let part = |sound, weight: f32| Part {
        sound,
        arrives: delay(distance),
        level: weight * loudness,
        cutoff: cutoff(distance),
        from,
        drift: Vec3::ZERO,
        distance,
    };
    let mut parts = Vec::new();
    // The discharge runs level through the cloud, this way.
    let angle = rolls.next() * std::f32::consts::TAU;
    let along = Vec3::new(angle.cos(), 0.0, angle.sin());
    match flash.kind {
        FlashKind::Ground => {
            let sizzle = 1.0 - smoothstep(SIZZLE_REACH.0, SIZZLE_REACH.1, distance);
            parts.push(part(SIZZLE, sizzle));
            let layers = weights(GROUND_RUNGS, distance);
            parts.extend(layers.iter().map(|(sound, weight)| part(*sound, *weight)));
            // The roll comes from the channel higher up and the cloud.
            parts.push(Part {
                arrives: delay(distance) + ROLL_AFTER,
                from: flash.source,
                ..part(ROLL, layers[0].1 * ROLL_LEVEL)
            });
        }
        FlashKind::InCloud => {
            let layers = weights(CLOUD_RUNGS, distance);
            parts.extend(layers.iter().map(|(sound, weight)| part(*sound, *weight)));
            // Overhead, the sound crosses the sky with the discharge
            // (about as long as the recording is).
            parts[0].from = flash.source - along * (flash.reach * 0.5);
            parts[0].drift = along * (flash.reach / OVERHEAD_SECONDS);
            parts.push(part(MID, layers[0].1 * CLOUD_BOOM));
        }
    }
    if flash.reach >= TAIL_MIN_REACH {
        let end = flash.source + along * (flash.reach * TAIL_SHARE);
        let far = distance + flash.reach * TAIL_SHARE;
        let tail = level(far) * strokes * TAIL_LEVEL;
        parts.extend(weights(TAIL_RUNGS, far.max(TAIL_RUNGS[0].1)).iter().map(
            |(sound, weight)| Part {
                sound: *sound,
                arrives: delay(far),
                level: weight * tail,
                cutoff: cutoff(far),
                from: end,
                drift: Vec3::ZERO,
                distance: far,
            },
        ));
    }
    parts.retain(|part| part.level >= SILENT);
    parts
}

/// Length of the overhead recordings, seconds.
const OVERHEAD_SECONDS: f32 = 10.0;

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The takes of each thunder sound, and the one each played last.
#[derive(Resource, Default, Debug)]
struct ThunderTakes(HashMap<&'static str, (Vec<Take>, Option<usize>)>);

impl ThunderTakes {
    /// Another take of a sound than the one before.
    fn pick(&mut self, sound: Sound, roll: f32) -> Option<Take> {
        let (takes, last) = self.0.get_mut(sound.id)?;
        let index = match (*last, takes.len()) {
            (_, 0) => return None,
            (Some(last), count) if count > 1 => {
                let other = ((roll * (count - 1) as f32) as usize).min(count - 2);
                if other >= last { other + 1 } else { other }
            }
            (_, count) => ((roll * count as f32) as usize).min(count - 1),
        };
        *last = Some(index);
        takes.get(index).cloned()
    }
}

/// A recording waiting for its sound to arrive.
#[derive(Debug)]
struct Waiting {
    part: Part,
    take: Take,
    speed: f32,
    /// Seconds until it starts.
    starts_in: f32,
}

/// Thunder on its way to the listener.
#[derive(Resource, Default, Debug)]
struct OnTheWay(Vec<Waiting>);

/// A playing recording, kept in the direction of its source.
#[derive(Component, Clone, Copy, Debug)]
struct Peal {
    from: Vec3,
    drift: Vec3,
    /// Seconds until its sound begins (the take's lead-in), and how far
    /// it then holds the other sounds down, dB.
    sounds_in: f32,
    duck: f32,
}

pub(super) fn build(app: &mut App) {
    app.world_mut()
        .resource_mut::<UsedSounds>()
        .0
        .extend([SIZZLE, CRACK, ROLL, MID, FAR, VERY_FAR, OVERHEAD]);
    app.init_resource::<ThunderTakes>()
        .init_resource::<OnTheWay>()
        .add_systems(Startup, load_takes)
        .add_systems(
            Update,
            (hear_flashes, start_peals, follow_sources, hold_down)
                .chain()
                .after(WeatherSystems::Storm),
        );
}

fn load_takes(bank: Res<SoundBank>, assets: Res<AssetServer>, mut takes: ResMut<ThunderTakes>) {
    let _span = crate::core::profile::span("audio::weather::thunder::load_takes");
    for sound in [SIZZLE, CRACK, ROLL, MID, FAR, VERY_FAR, OVERHEAD] {
        takes.0.insert(sound.id, (bank.takes(&assets, sound), None));
    }
}

/// Sends each new flash's thunder on its way.
fn hear_flashes(
    mut flashes: MessageReader<LightningFlash>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut takes: ResMut<ThunderTakes>,
    mut on_the_way: ResMut<OnTheWay>,
) {
    let Ok(camera) = camera.single() else {
        flashes.clear();
        return;
    };
    let ear = camera.translation();
    for LightningFlash(flash) in flashes.read() {
        let mut rolls = Rolls::new(u64::from(flash.seed) ^ 0x7A3E);
        let speed = 1.0 + (rolls.next() * 2.0 - 1.0) * SPEED_SPREAD;
        for part in peal(flash, ear) {
            let Some(take) = takes.pick(part.sound, rolls.next()) else {
                continue;
            };
            debug!(
                "thunder: {} from {:.1} km in {:.1} s, {:.0} dB",
                part.sound.id,
                part.distance / 1000.0,
                part.arrives,
                20.0 * part.level.log10()
            );
            on_the_way.0.push(Waiting {
                // The take's own silence is over when the sound arrives.
                starts_in: part.arrives - take.onset_seconds / speed,
                part,
                take,
                speed,
            });
        }
    }
}

/// Starts the recordings whose sound has arrived.
fn start_peals(
    mut commands: Commands,
    time: Res<Time>,
    bank: Res<SoundBank>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut on_the_way: ResMut<OnTheWay>,
) {
    if on_the_way.0.is_empty() {
        return;
    }
    let dt = time.delta_secs();
    let ear = camera
        .single()
        .map_or(Vec3::ZERO, GlobalTransform::translation);
    on_the_way
        .bypass_change_detection()
        .0
        .retain_mut(|waiting| {
            // A sound due within this frame starts now, late by less than
            // the frame.
            if waiting.starts_in > dt {
                waiting.starts_in -= dt;
                return true;
            }
            let Waiting {
                part, take, speed, ..
            } = waiting;
            let mut spatial = spatial_node();
            let air = &mut spatial.distance_attenuation;
            // No distance law: the level is given. The low-pass is the one
            // for the real distance, reached in full where the sound is put.
            air.distance_gain_factor = 0.0;
            air.max_muffle_distance = PLACED;
            air.max_distance_muffle_cutoff_hz = part.cutoff;
            let far = smoothstep(LEVEL_NEAR, PANNING_FAR, part.distance);
            spatial.panning_threshold = PANNING.0 + (PANNING.1 - PANNING.0) * far;
            spatial.downmix = false;
            // A strike so close that the sound is here before the take's
            // silence has played: skip into the take.
            let skip = (-waiting.starts_in).max(0.0) * *speed;
            let sounds_in = waiting.starts_in.max(0.0) + (take.onset_seconds - skip) / *speed;
            commands.spawn((
                Peal {
                    from: part.from,
                    drift: part.drift,
                    sounds_in: sounds_in.max(1e-3),
                    // The far end of a discharge holds less, by its
                    // level.
                    duck: duck(part.distance) * (part.level / level(part.distance)).min(1.0),
                },
                Transform::from_translation(placed(part.from, ear)),
                WeatherThunder,
                SamplePlayer::new(take.sample.clone())
                    .with_volume(amplitude(part.level * bank.gain(part.sound).amp())),
                PlaybackSettings {
                    play_from: PlayFrom::Seconds(f64::from(skip)),
                    speed: f64::from(*speed),
                    ..default()
                },
                sample_effects![VolumeNode::default(), spatial],
            ));
            false
        });
}

/// Where a recording is put for a source at `from`: towards it.
fn placed(from: Vec3, ear: Vec3) -> Vec3 {
    ear + (from - ear).normalize_or(Vec3::Y) * PLACED
}

/// Keeps every playing recording in the direction of its source as the
/// listener turns and moves, and carries the moving ones along.
fn follow_sources(
    time: Res<Time>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut peals: Query<(&mut Peal, &mut Transform)>,
) {
    let Ok(camera) = camera.single() else {
        return;
    };
    let ear = camera.translation();
    for (mut peal, mut transform) in &mut peals {
        let drift = peal.drift * time.delta_secs();
        peal.from += drift;
        transform.translation = placed(peal.from, ear);
    }
}

/// Holds the other sounds down as each peal's sound begins, and lets
/// them back up as it dies away.
fn hold_down(time: Res<Time>, mut ducking: ResMut<Ducking>, mut peals: Query<&mut Peal>) {
    let dt = time.delta_secs();
    let mut held = ducking.decibels * (-dt / DUCK_RELEASE).exp();
    if held < DUCK_GONE {
        held = 0.0;
    }
    for mut peal in &mut peals {
        if peal.sounds_in <= 0.0 {
            continue;
        }
        peal.sounds_in -= dt;
        if peal.sounds_in <= 0.0 {
            held = held.max(peal.duck);
        }
    }
    if ducking.decibels != held {
        ducking.decibels = held;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ground(distance: f32) -> Flash {
        Flash::ground(
            Vec3::new(distance, 1_500.0, 300.0),
            Vec3::new(distance, 0.0, 0.0),
            3_000.0,
            1.0,
            7,
        )
    }

    fn cloud(distance: f32) -> Flash {
        Flash::in_cloud(
            Vec3::new(distance, 0.0, 0.0),
            Vec3::new(distance, 0.0, 0.0),
            5_000.0,
            1.0,
            7,
        )
    }

    fn sounds(parts: &[Part]) -> Vec<&'static str> {
        parts.iter().map(|part| part.sound.id).collect()
    }

    #[test]
    fn counting_seconds_gives_the_distance() {
        assert!((delay(3_430.0) - 10.0).abs() < 1e-4);
        for distance in [120.0, 1_000.0, 3_430.0, 12_000.0] {
            let parts = peal(&ground(distance), Vec3::ZERO);
            let first = parts.iter().map(|p| p.arrives).fold(f32::MAX, f32::min);
            assert!(
                (first * SPEED_OF_SOUND - distance).abs() < 1.0,
                "{distance}: {first}"
            );
        }
    }

    #[test]
    fn each_distance_has_its_recordings() {
        let near = sounds(&peal(&ground(120.0), Vec3::ZERO));
        for id in ["T07", "T01", "T02"] {
            assert!(near.contains(&id), "{near:?}");
        }
        assert!(!near.contains(&"T05"), "{near:?}");
        let mid = sounds(&peal(&ground(2_500.0), Vec3::ZERO));
        assert!(mid.contains(&"T03") && !mid.contains(&"T07"), "{mid:?}");
        assert!(!mid.contains(&"T01"), "{mid:?}");
        let far = sounds(&peal(&ground(16_000.0), Vec3::ZERO));
        assert!(far.iter().all(|id| *id == "T05"), "{far:?}");
        assert!(peal(&ground(26_000.0), Vec3::ZERO).is_empty());
        // No crack from a flash that stays in the cloud.
        let overhead = sounds(&peal(&cloud(3_000.0), Vec3::ZERO));
        assert!(overhead.contains(&"T06"), "{overhead:?}");
        assert!(!overhead.contains(&"T01") && !overhead.contains(&"T07"));
    }

    #[test]
    fn crossfades_keep_the_power() {
        for distance in [200.0, 300.0, 900.0, 2_500.0, 4_000.0, 9_000.0, 14_000.0] {
            let power: f32 = weights(GROUND_RUNGS, distance)
                .iter()
                .map(|(_, weight)| weight * weight)
                .sum();
            assert!((power - 1.0).abs() < 1e-4, "{distance}: {power}");
        }
        let gone = weights(GROUND_RUNGS, AUDIBLE);
        assert!(gone.iter().all(|(_, weight)| *weight < 1e-4), "{gone:?}");
    }

    #[test]
    fn farther_is_quieter_and_duller() {
        let distances = [100.0, 400.0, 1_500.0, 5_000.0, 12_000.0, 24_000.0];
        for pair in distances.windows(2) {
            assert!(level(pair[1]) <= level(pair[0]));
            assert!(cutoff(pair[1]) <= cutoff(pair[0]));
        }
        assert_eq!(level(100.0), 1.0);
        assert_eq!(cutoff(100.0), CUTOFF_OPEN);
        assert!(level(12_000.0) < 0.4 && cutoff(12_000.0) < 600.0);
        for pair in distances.windows(2) {
            assert!(duck(pair[1]) <= duck(pair[0]));
        }
        assert_eq!(duck(100.0), DUCK_DECIBELS);
        assert!((duck(DUCK_MID) - DUCK_DECIBELS * 2.0 / 3.0).abs() < 1e-4);
        assert!((0.0..1e-4).contains(&duck(20_000.0)));
    }

    #[test]
    fn a_long_flash_rolls_for_longer() {
        let last = |reach: f32| {
            let mut flash = ground(3_000.0);
            flash.reach = reach;
            peal(&flash, Vec3::ZERO)
                .iter()
                .map(|p| p.arrives)
                .fold(0.0, f32::max)
        };
        assert!(last(8_000.0) > last(2_000.0) + 5.0);
        assert!((last(1_000.0) - delay(ground(3_000.0).distance(Vec3::ZERO))).abs() < 0.5);
    }

    #[test]
    fn takes_do_not_repeat() {
        let take = || Take {
            sample: Handle::default(),
            peak_seconds: 0.0,
            onset_seconds: 0.0,
            seconds: 0.0,
        };
        let mut takes = ThunderTakes::default();
        takes.0.insert("T01", (vec![take(), take(), take()], None));
        let mut rolls = Rolls::new(3);
        let mut last = None;
        for _ in 0..50 {
            takes.pick(CRACK, rolls.next()).unwrap();
            let now = takes.0["T01"].1;
            assert_ne!(now, last);
            last = now;
        }
        assert!(takes.pick(ROLL, 0.5).is_none());
    }
}
