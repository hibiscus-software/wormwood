/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The ambience: a quiet rural bed that follows the time of day and the
//! weather, with sparse distant details. Stage 09 makes it seasonal; these
//! are the autumn sounds.
//!
//! - **Beds.** Day (A01), night (A02) and dawn (A03) loops, all playing,
//!   weighted by the sun's altitude with equal power. Dawn belongs to the
//!   morning; in the evening the day fades straight into the night.
//! - **Weather.** Wind, rain and storms quieten the bed: birds keep down,
//!   and the wind covers what is left. Fog leaves it as it is.
//! - **Details.** Distant crows by day (A08) and a distant dog from evening
//!   into the night (A09), at random times, a few hundred metres away in a
//!   random direction. The takes were recorded far off, so they play at their
//!   own level from [`DETAIL_REFERENCE_METRES`] and fade with distance and
//!   air absorption beyond it. Rain and strong wind keep them away.

use bevy::prelude::*;
use bevy_seedling::prelude::*;

use crate::{
    audio::engine::{
        AmbienceBeds, AmbienceSpatial, Sound, SoundBank, Take, UsedSounds, amplitude, set_volume,
        spatial_node,
    },
    core::time::WorldClock,
    render::MainCamera,
    sky::SkyState,
    weather::WeatherState,
};

const CATEGORY: &str = "ambience";
const DAY: Sound = Sound::new(CATEGORY, "A01");
const NIGHT: Sound = Sound::new(CATEGORY, "A02");
const DAWN: Sound = Sound::new(CATEGORY, "A03");
const CROWS: Sound = Sound::new(CATEGORY, "A08");
const DOG: Sound = Sound::new(CATEGORY, "A09");

/// Seconds the bed's weights take to follow the sky and weather.
const BED_SMOOTHING: f32 = 4.0;
/// Distant details play at their own level from this distance.
const DETAIL_REFERENCE_METRES: f32 = 150.0;

/// One bed loop.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Bed {
    Day,
    Night,
    Dawn,
}

impl Bed {
    fn sound(self) -> Sound {
        match self {
            Self::Day => DAY,
            Self::Night => NIGHT,
            Self::Dawn => DAWN,
        }
    }
}

/// A distant detail: when it may happen, how often, how far away.
#[derive(Clone, Copy, Debug)]
struct Detail {
    sound: Sound,
    /// Mean seconds between occurrences at full activity.
    mean_interval: f32,
    /// Distance range, metres, and height above the listener.
    distance: (f32, f32),
    height: (f32, f32),
}

const DETAILS: [Detail; 2] = [
    Detail {
        sound: CROWS,
        mean_interval: 75.0,
        distance: (150.0, 450.0),
        height: (5.0, 25.0),
    },
    Detail {
        sound: DOG,
        mean_interval: 120.0,
        distance: (300.0, 900.0),
        height: (-2.0, 0.0),
    },
];

/// Bed weights, detail takes and timers.
#[derive(Resource, Debug)]
struct Ambience {
    /// Smoothed weight of each bed (day, night, dawn) and the weather damping.
    weights: [f32; 3],
    damping: f32,
    takes: [Vec<Take>; 2],
    /// Seconds until each detail is next considered.
    wait: [f32; 2],
    rng: u64,
}

impl Ambience {
    fn random(&mut self) -> f32 {
        // xorshift64
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A wait drawn from an exponential distribution (a Poisson process).
    fn wait(&mut self, mean: f32) -> f32 {
        -mean * (1.0 - self.random()).max(1e-6).ln()
    }
}

pub(super) fn build(app: &mut App) {
    let mut used = app.world_mut().resource_mut::<UsedSounds>();
    used.0.extend([DAY, NIGHT, DAWN, CROWS, DOG]);
    app.add_systems(Startup, start_beds)
        .add_systems(Update, (mix_beds, play_details).chain());
}

fn start_beds(mut commands: Commands, bank: Res<SoundBank>, assets: Res<AssetServer>) {
    let _span = crate::core::profile::span("audio::ambience::start_beds");
    for bed in [Bed::Day, Bed::Night, Bed::Dawn] {
        let Some(sample) = bank.looped(&assets, bed.sound()) else {
            continue;
        };
        commands.spawn((
            bed,
            AmbienceBeds,
            SamplePlayer::new(sample).looping(),
            sample_effects![VolumeNode {
                volume: Volume::SILENT,
                ..default()
            }],
        ));
    }
    let mut ambience = Ambience {
        weights: [0.0; 3],
        damping: 1.0,
        takes: DETAILS.map(|detail| bank.takes(&assets, detail.sound)),
        wait: [0.0; 2],
        rng: 0x2545_f491_4f6c_dd1d,
    };
    for (i, detail) in DETAILS.iter().enumerate() {
        ambience.wait[i] = ambience.wait(detail.mean_interval);
    }
    commands.insert_resource(ambience);
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Raw weights of day, night and dawn for the sun's altitude (degrees)
/// and whether it is morning (0 to 1), normalised to equal power.
pub fn bed_weights(sun_altitude_deg: f32, morning: f32) -> [f32; 3] {
    let day = smoothstep(-4.0, 6.0, sun_altitude_deg);
    let night = 1.0 - smoothstep(-10.0, -2.0, sun_altitude_deg);
    let dawn = morning
        * smoothstep(-11.0, -5.0, sun_altitude_deg)
        * (1.0 - smoothstep(5.0, 14.0, sun_altitude_deg));
    let raw = [day * (1.0 - 0.7 * dawn), night * (1.0 - dawn), dawn];
    let power: f32 = raw.iter().map(|w| w * w).sum();
    if power <= 1e-6 {
        return [0.0; 3];
    }
    raw.map(|w| w / power.sqrt())
}

/// How much the weather leaves of the ambience, 0 to 1.
pub fn weather_damping(weather: &WeatherState) -> f32 {
    (1.0 - 0.75 * smoothstep(4.0, 12.0, weather.wind_speed))
        * (1.0 - 0.6 * smoothstep(0.2, 4.0, weather.precipitation))
        * (1.0 - 0.5 * weather.storm_energy)
}

fn mix_beds(
    time: Res<Time>,
    (clock, sky, weather): (Res<WorldClock>, Res<SkyState>, Res<WeatherState>),
    bank: Res<SoundBank>,
    ambience: Option<ResMut<Ambience>>,
    beds: Query<(&Bed, &SampleEffects)>,
    mut volumes: Query<&mut VolumeNode>,
) {
    let Some(mut ambience) = ambience else {
        return;
    };
    let hours = clock.local().hours as f32;
    let morning = 1.0 - smoothstep(11.0, 13.0, hours);
    let target = bed_weights(sky.sun_altitude.to_degrees(), morning);
    let follow = 1.0 - (-time.delta_secs() / BED_SMOOTHING).exp();
    for (weight, target) in ambience.weights.iter_mut().zip(target) {
        *weight += (target - *weight) * follow;
    }
    let damping = weather_damping(&weather);
    ambience.damping += (damping - ambience.damping) * follow;
    for (bed, effects) in &beds {
        let index = match bed {
            Bed::Day => 0,
            Bed::Night => 1,
            Bed::Dawn => 2,
        };
        let amp = ambience.weights[index] * ambience.damping * bank.gain(bed.sound()).amp();
        set_volume(&mut volumes, effects, amplitude(amp));
    }
}

/// How active each detail is now: crows by day, the dog from evening into
/// the night; neither in rain or strong wind.
fn activity(detail: usize, sun_altitude_deg: f32, hours: f32, weather: &WeatherState) -> f32 {
    let quiet = (1.0 - smoothstep(0.3, 1.5, weather.precipitation))
        * (1.0 - smoothstep(6.0, 10.0, weather.wind_speed));
    let time = match detail {
        0 => smoothstep(-6.0, 2.0, sun_altitude_deg),
        _ => {
            let evening = smoothstep(16.0, 19.0, hours);
            let night = 1.0 - smoothstep(1.0, 4.0, hours);
            evening.max(night)
        }
    };
    time * quiet
}

fn play_details(
    mut commands: Commands,
    time: Res<Time>,
    (clock, sky, weather): (Res<WorldClock>, Res<SkyState>, Res<WeatherState>),
    bank: Res<SoundBank>,
    ambience: Option<ResMut<Ambience>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
) {
    let (Some(mut ambience), Ok(camera)) = (ambience, camera.single()) else {
        return;
    };
    let hours = clock.local().hours as f32;
    for (i, detail) in DETAILS.iter().enumerate() {
        ambience.wait[i] -= time.delta_secs();
        if ambience.wait[i] > 0.0 {
            continue;
        }
        ambience.wait[i] = ambience.wait(detail.mean_interval);
        // Thin the process by activity: at 0.3 only three in ten happen.
        let chance = activity(i, sky.sun_altitude.to_degrees(), hours, &weather);
        if ambience.random() >= chance || ambience.takes[i].is_empty() {
            continue;
        }
        let take_index = (ambience.random() * ambience.takes[i].len() as f32) as usize;
        let take = ambience.takes[i][take_index.min(ambience.takes[i].len() - 1)].clone();
        let angle = ambience.random() * std::f32::consts::TAU;
        let distance =
            detail.distance.0 + ambience.random() * (detail.distance.1 - detail.distance.0);
        let height = detail.height.0 + ambience.random() * (detail.height.1 - detail.height.0);
        let at = camera.translation()
            + Vec3::new(angle.cos() * distance, height, angle.sin() * distance);
        let mut spatial = spatial_node();
        spatial.distance_attenuation.reference_distance = DETAIL_REFERENCE_METRES;
        let level = bank.gain(detail.sound).amp() * ambience.damping;
        debug!(
            "ambience: {} at {distance:.0} m, activity {chance:.2}",
            detail.sound.id
        );
        commands.spawn((
            Transform::from_translation(at),
            AmbienceSpatial,
            SamplePlayer::new(take.sample).with_volume(amplitude(level)),
            sample_effects![VolumeNode::default(), spatial],
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beds_follow_the_sun() {
        let noon = bed_weights(30.0, 0.0);
        assert!(noon[0] > 0.99 && noon[1] < 0.01 && noon[2] < 0.01);
        let midnight = bed_weights(-40.0, 1.0);
        assert!(midnight[1] > 0.99);
        let dawn = bed_weights(0.0, 1.0);
        assert!(dawn[2] > dawn[0] && dawn[2] > dawn[1], "{dawn:?}");
        // Dusk: no dawn chorus.
        assert!(bed_weights(0.0, 0.0)[2] < 1e-6);
        // Equal power and continuous through the twilight.
        let mut previous = bed_weights(-20.0, 1.0);
        for step in 1..400 {
            let w = bed_weights(-20.0 + step as f32 * 0.1, 1.0);
            let power: f32 = w.iter().map(|v| v * v).sum();
            assert!((power - 1.0).abs() < 1e-4);
            for (a, b) in w.iter().zip(previous) {
                assert!((a - b).abs() < 0.05);
            }
            previous = w;
        }
    }

    #[test]
    fn weather_quietens() {
        let calm = WeatherState {
            wind_speed: 1.0,
            precipitation: 0.0,
            storm_energy: 0.0,
            ..default()
        };
        let storm = WeatherState {
            wind_speed: 12.0,
            precipitation: 10.0,
            storm_energy: 1.0,
            ..default()
        };
        assert!(weather_damping(&calm) > 0.99);
        assert!(weather_damping(&storm) < 0.1);
    }
}
