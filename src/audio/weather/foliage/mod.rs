/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The sound of the plants in the wind and the rain, from the plants that
//! stand round the listener (`world::vegetation::placement::Stand`).
//!
//! - **Voices.** Plants that sound alike share a voice: birch, aspen,
//!   alder, willow and hazel (F01 in a breeze, F02 in strong wind), pine
//!   (F03, F04), oak (F05), reeds and dead weeds (F07). All loops play;
//!   the wind in the crowns sets which is heard.
//! - **Who is heard.** A few times a second the plants within earshot are
//!   added up for each voice: a plant counts by the size of its crown and
//!   falls off with the square of its distance. The sum sets the voice's
//!   level (one tree is quiet, a wood is not much louder than its edge),
//!   and the plants' weighted middle sets where it comes from: the voice's
//!   emitter sits a few metres from the head in that direction, or at the
//!   head when the plants stand all round.
//! - **Wind.** Each voice takes the wind at its plants' middle, raised to
//!   their crown height (the wind field is the wind at 2 m), so a gust is
//!   heard in a treeline when it gets there, not when it reaches the
//!   listener.
//! - **Timber.** In strong wind single trees near by creak (F08) and their
//!   branches knock (F09), at the tree, at random moments that come more
//!   often as the wind rises.
//! - **Rain.** R09, rain on leaves, plays overhead by how hard it rains
//!   and how much crown is over the listener's head.
//!
//! - **Season.** A voice is as loud as its plants have leaves
//!   (`world::vegetation::season`): a bare wood only hisses.
//!
//! Every level moves a little each frame, so nothing jumps.

use bevy::{ecs::system::SystemParam, platform::collections::HashMap, prelude::*};
use bevy_seedling::prelude::*;

use super::rain::{RainEar, surface_level};
use crate::{
    audio::engine::{
        Sound, SoundBank, Take, UsedSounds, WeatherSpatial, amplitude, set_volume, spatial_node,
    },
    render::MainCamera,
    world::{
        terrain::Heightmap,
        vegetation::{
            placement::{Placed, Stand},
            season::Foliage,
        },
        wind::{GustField, Wind, WindSystems},
    },
};

const FOLIAGE: &str = "foliage";

const LEAVES: Sound = Sound::new(FOLIAGE, "F01");
const LEAVES_STRONG: Sound = Sound::new(FOLIAGE, "F02");
const PINES: Sound = Sound::new(FOLIAGE, "F03");
const PINES_STRONG: Sound = Sound::new(FOLIAGE, "F04");
const OAK: Sound = Sound::new(FOLIAGE, "F05");
const REEDS: Sound = Sound::new(FOLIAGE, "F07");
const CREAK: Sound = Sound::new(FOLIAGE, "F08");
const KNOCK: Sound = Sound::new(FOLIAGE, "F09");
const RAIN_ON_LEAVES: Sound = Sound::new("weather/rain", "R09");

/// Seconds between two counts of the plants round the listener.
const SURVEY_SECONDS: f32 = 0.15;
/// Side of a cell of the index, metres.
const CELL: f32 = 16.0;
/// Smoothing, seconds: a voice's level and place, and the wind it hears.
const LEVEL_SMOOTHING: f32 = 0.5;
const PLACE_SMOOTHING: f32 = 0.8;
const WIND_SMOOTHING: f32 = 0.4;
/// How far from the head a voice's emitter sits when all its plants are
/// to one side, metres.
const EMITTER_METRES: f32 = 6.0;
const PANNING: f32 = 0.6;
/// The wind field's height, metres, and how fast the wind rises above it
/// (per doubling of height, as a share: a logarithmic profile).
const WIND_HEIGHT: f32 = 2.0;
const WIND_RISE: f32 = 0.2;
/// Timber: the trees that may creak or knock are the nearest few within
/// this distance.
const TIMBER_METRES: f32 = 30.0;
const TIMBER_TREES: usize = 8;
/// The smallest tree that creaks, and that has branches to knock, metres.
const CREAK_HEIGHT: f32 = 10.0;
const KNOCK_HEIGHT: f32 = 6.0;
/// How high on the tree each is heard, as a share of its height.
const CREAK_AT: f32 = 0.35;
const KNOCK_AT: f32 = 0.65;
/// What is left of a voice when its plants are bare.
const BARE_LEVEL: f32 = 0.15;
/// The rain on the leaves is heard from this far overhead, metres.
const CANOPY_METRES: f32 = 5.0;

/// Plants that sound alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    Broadleaf,
    Pine,
    Oak,
    Herbs,
}

impl Voice {
    pub const ALL: [Self; 4] = [Self::Broadleaf, Self::Pine, Self::Oak, Self::Herbs];

    /// The voice of a species, by its name in the species table.
    pub fn of(species: &str) -> Option<Self> {
        match species {
            "silver_birch" | "aspen" | "black_alder" | "white_willow" | "hazel" => {
                Some(Self::Broadleaf)
            }
            "scots_pine" => Some(Self::Pine),
            "pedunculate_oak" => Some(Self::Oak),
            "common_reed" | "dead_weed" => Some(Self::Herbs),
            _ => None,
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    /// The leaf sets (`surfaces.ron`) whose leaves make its sound; none
    /// for dead stalks, which rattle whatever the season.
    fn leaf_sets(self) -> &'static [&'static str] {
        match self {
            Self::Broadleaf => &["birch", "aspen", "alder", "willow"],
            Self::Pine => &["pine_needles"],
            Self::Oak => &["oak"],
            Self::Herbs => &[],
        }
    }

    /// How much of its sound is left with the leaves its plants have
    /// now: all of it in full leaf, the hiss of bare twigs with none.
    pub fn in_leaf(self, foliage: &Foliage) -> f32 {
        let sets = self.leaf_sets();
        if sets.is_empty() {
            return 1.0;
        }
        let density = sets.iter().map(|set| foliage.density(set)).sum::<f32>() / sets.len() as f32;
        BARE_LEVEL + (1.0 - BARE_LEVEL) * density
    }

    /// How far its plants are heard, metres; the distance inside which a
    /// plant gets no louder; and the sum at which the voice is nearly at
    /// its full level.
    fn reach(self) -> (f32, f32, f32) {
        match self {
            Self::Herbs => (25.0, 3.0, 1.0),
            _ => (80.0, 8.0, 1.5),
        }
    }

    /// What one plant adds at no distance: the area of a tree's crown; a
    /// reed or a weed counts as one.
    fn loudness(self, plant: &Placed) -> f32 {
        match self {
            Self::Herbs => 1.0,
            _ => plant.crown * plant.crown,
        }
    }

    /// The gains of its breeze and strong-wind loops in a wind of `speed`
    /// m/s at the crowns. A voice with one loop has no second gain.
    pub fn layers(self, speed: f32) -> (f32, f32) {
        let v = speed;
        match self {
            Self::Broadleaf => (
                smoothstep(0.8, 3.0, v) * (1.0 - smoothstep(6.0, 11.0, v)) * rise(v, 3.0),
                smoothstep(5.5, 11.0, v) * rise(v, 10.0),
            ),
            Self::Pine => (
                smoothstep(1.5, 4.0, v) * (1.0 - smoothstep(7.0, 12.0, v)) * rise(v, 4.0),
                smoothstep(6.0, 12.0, v) * rise(v, 11.0),
            ),
            Self::Oak => (smoothstep(2.0, 6.0, v) * rise(v, 6.0), 0.0),
            Self::Herbs => (smoothstep(0.8, 3.0, v) * rise(v, 4.0), 0.0),
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A loop recorded in a wind of `recorded` m/s, louder in more wind and
/// quieter in less.
fn rise(speed: f32, recorded: f32) -> f32 {
    (speed / recorded).clamp(0.5, 1.4)
}

/// The wind at a crown `height` metres up, as a multiple of the field's.
fn crown_wind(height: f32) -> f32 {
    1.0 + WIND_RISE * (height.max(WIND_HEIGHT) / WIND_HEIGHT).log2()
}

/// How often a tree creaks and its branches knock, per second, in a wind
/// of `speed` m/s at the crowns.
fn timber_rates(speed: f32) -> (f32, f32) {
    (
        0.2 * smoothstep(8.0, 16.0, speed),
        0.35 * smoothstep(6.0, 14.0, speed),
    )
}

/// One voice as heard from a spot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heard {
    /// 0 (none in earshot) to 1 (all round).
    pub level: f32,
    /// Where it comes from, level: zero when its plants stand all round,
    /// length 1 when they are all in one direction.
    pub towards: Vec2,
    /// The plants' middle, as an offset from the spot, and their height.
    pub middle: Vec2,
    pub height: f32,
}

/// The plants round a spot, as the ear takes them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Survey {
    pub voices: [Heard; 4],
    /// How much crown is overhead, 0 to 1.
    pub canopy: f32,
    /// The nearest trees: where they stand and how tall they are.
    pub trees: Vec<(Vec2, f32)>,
}

/// Adds up `plants` as heard from `at`.
pub fn survey<'a>(plants: impl Iterator<Item = &'a Placed>, at: Vec2) -> Survey {
    let mut sums = [(0.0f32, Vec2::ZERO, Vec2::ZERO, 0.0f32); 4];
    let mut canopy = 0.0f32;
    let mut trees: Vec<(f32, Vec2, f32)> = Vec::new();
    for plant in plants {
        let Some(voice) = Voice::of(plant.species) else {
            continue;
        };
        let offset = plant.xz - at;
        let distance = offset.length();
        let (reach, near, _) = voice.reach();
        if distance > reach {
            continue;
        }
        // Fades out over the last quarter of the reach, so a plant that
        // comes into earshot does not switch on.
        let edge = 1.0 - smoothstep(0.75 * reach, reach, distance);
        let weight = edge * voice.loudness(plant) / (distance * distance + near * near);
        let sum = &mut sums[voice.index()];
        sum.0 += weight;
        sum.1 += weight * offset / distance.max(1e-3);
        sum.2 += weight * offset;
        sum.3 += weight * plant.height;
        if voice != Voice::Herbs && plant.height >= KNOCK_HEIGHT {
            canopy = canopy.max(1.0 - smoothstep(0.5 * plant.crown, 1.1 * plant.crown, distance));
            if distance <= TIMBER_METRES {
                trees.push((distance, plant.xz, plant.height));
            }
        }
    }
    trees.sort_by(|a, b| a.0.total_cmp(&b.0));
    trees.truncate(TIMBER_TREES);
    let mut voices = [Heard::default(); 4];
    for (voice, (total, towards, middle, height)) in Voice::ALL.into_iter().zip(sums) {
        if total > 0.0 {
            let (_, _, full) = voice.reach();
            voices[voice.index()] = Heard {
                level: 1.0 - (-3.0 * total / full).exp(),
                towards: towards / total,
                middle: middle / total,
                height: height / total,
            };
        }
    }
    Survey {
        voices,
        canopy,
        trees: trees.into_iter().map(|(_, xz, h)| (xz, h)).collect(),
    }
}

/// The stand's plants by cell, so a count reads only those in earshot.
#[derive(Debug, Default)]
struct Index {
    cells: HashMap<IVec2, Vec<u32>>,
}

impl Index {
    fn cell(xz: Vec2) -> IVec2 {
        (xz / CELL).floor().as_ivec2()
    }

    fn of(plants: &[Placed]) -> Self {
        let mut cells: HashMap<IVec2, Vec<u32>> = HashMap::default();
        for (i, plant) in plants.iter().enumerate() {
            if Voice::of(plant.species).is_some() {
                cells
                    .entry(Self::cell(plant.xz))
                    .or_default()
                    .push(i as u32);
            }
        }
        Self { cells }
    }

    /// The plants within `radius` of `at`, and some just beyond.
    fn near<'a>(
        &'a self,
        plants: &'a [Placed],
        at: Vec2,
        radius: f32,
    ) -> impl Iterator<Item = &'a Placed> {
        let low = Self::cell(at - Vec2::splat(radius));
        let high = Self::cell(at + Vec2::splat(radius));
        (low.y..=high.y)
            .flat_map(move |y| (low.x..=high.x).map(move |x| IVec2::new(x, y)))
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .filter_map(|&i| plants.get(i as usize))
    }
}

/// The trees round a spot, for whoever else wants them counted (a
/// shot's tail is the forest's among trees, handoff W7): read from the
/// cells the foliage sound already keeps, so a count costs the few
/// cells round the spot.
#[derive(SystemParam)]
pub struct Trees<'w> {
    stand: Option<Res<'w, Stand>>,
    ear: Option<Res<'w, FoliageEar>>,
}

impl Trees<'_> {
    /// How many trees stand within `radius` of `at`; none where the
    /// stand is not planted yet.
    pub fn within(&self, at: Vec2, radius: f32) -> usize {
        let (Some(stand), Some(ear)) = (&self.stand, &self.ear) else {
            return 0;
        };
        trees_within(ear.index.near(&stand.plants, at, radius), at, radius)
    }
}

/// Of `plants`, the trees (nothing lower than a crown that can knock)
/// within `radius` of `at`.
fn trees_within<'a>(plants: impl Iterator<Item = &'a Placed>, at: Vec2, radius: f32) -> usize {
    plants
        .filter(|plant| {
            plant.height >= KNOCK_HEIGHT
                && Voice::of(plant.species).is_some_and(|voice| voice != Voice::Herbs)
                && plant.xz.distance_squared(at) <= radius * radius
        })
        .count()
}

/// One loop.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Layer {
    /// A voice's breeze loop, or its strong-wind loop.
    Voice(Voice, bool),
    RainOnLeaves,
}

impl Layer {
    const ALL: [Self; 7] = [
        Self::Voice(Voice::Broadleaf, false),
        Self::Voice(Voice::Broadleaf, true),
        Self::Voice(Voice::Pine, false),
        Self::Voice(Voice::Pine, true),
        Self::Voice(Voice::Oak, false),
        Self::Voice(Voice::Herbs, false),
        Self::RainOnLeaves,
    ];

    fn sound(self) -> Sound {
        match self {
            Self::Voice(Voice::Broadleaf, false) => LEAVES,
            Self::Voice(Voice::Broadleaf, true) => LEAVES_STRONG,
            Self::Voice(Voice::Pine, false) => PINES,
            Self::Voice(Voice::Pine, true) => PINES_STRONG,
            Self::Voice(Voice::Oak, _) => OAK,
            Self::Voice(Voice::Herbs, _) => REEDS,
            Self::RainOnLeaves => RAIN_ON_LEAVES,
        }
    }
}

/// What the foliage sound follows from frame to frame.
#[derive(Resource, Debug)]
struct FoliageEar {
    index: Index,
    /// The last count, and what is heard of it (smoothed).
    counted: Survey,
    heard: [Heard; 4],
    canopy: f32,
    /// The wind in each voice's crowns, m/s, smoothed.
    wind: [f32; 4],
    since_survey: f32,
    /// Seconds to the next creak and the next knock.
    next_creak: f32,
    next_knock: f32,
    creaks: Vec<Take>,
    knocks: Vec<Take>,
    rng: u64,
}

impl FoliageEar {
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
    used.0.extend(Layer::ALL.map(Layer::sound));
    used.0.extend([CREAK, KNOCK]);
    app.add_systems(Startup, start_layers).add_systems(
        Update,
        (
            index_stand.run_if(resource_exists_and_changed::<Stand>),
            listen,
            (mix_layers, place_emitters, sound_timber),
        )
            .chain()
            .after(WindSystems),
    );
}

fn start_layers(mut commands: Commands, bank: Res<SoundBank>, assets: Res<AssetServer>) {
    let _span = crate::core::profile::span("audio::weather::foliage::start_layers");
    for layer in Layer::ALL {
        let Some(sample) = bank.looped(&assets, layer.sound()) else {
            continue;
        };
        let mut spatial = spatial_node();
        spatial.distance_attenuation.reference_distance = EMITTER_METRES;
        spatial.panning_threshold = PANNING;
        // Keep stereo loops wide: each channel is placed on its own.
        spatial.downmix = false;
        commands.spawn((
            layer,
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
    commands.insert_resource(FoliageEar {
        index: Index::default(),
        counted: Survey::default(),
        heard: default(),
        canopy: 0.0,
        wind: [0.0; 4],
        since_survey: SURVEY_SECONDS,
        next_creak: 0.0,
        next_knock: 0.0,
        creaks: bank.takes(&assets, CREAK),
        knocks: bank.takes(&assets, KNOCK),
        rng: 0x2545_f491_4f6c_dd1d,
    });
}

fn index_stand(stand: Res<Stand>, ear: Option<ResMut<FoliageEar>>) {
    if let Some(mut ear) = ear {
        ear.index = Index::of(&stand.plants);
        ear.since_survey = SURVEY_SECONDS;
    }
}

/// Counts the plants round the listener now and then, and follows the
/// count and the wind in the crowns.
fn listen(
    time: Res<Time>,
    wind: Res<Wind>,
    field: Res<GustField>,
    stand: Option<Res<Stand>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    ear: Option<ResMut<FoliageEar>>,
) {
    let (Some(mut ear), Some(stand), Ok(camera)) = (ear, stand, camera.single()) else {
        return;
    };
    let ear = &mut *ear;
    let dt = time.delta_secs();
    let at = camera.translation().xz();
    ear.since_survey += dt;
    if ear.since_survey >= SURVEY_SECONDS {
        ear.since_survey = 0.0;
        let reach = Voice::ALL
            .iter()
            .map(|voice| voice.reach().0)
            .fold(0.0, f32::max);
        ear.counted = survey(ear.index.near(&stand.plants, at, reach), at);
    }
    let follow = |seconds: f32| 1.0 - (-dt / seconds).exp();
    for voice in Voice::ALL {
        let i = voice.index();
        let counted = ear.counted.voices[i];
        let heard = &mut ear.heard[i];
        heard.level += (counted.level - heard.level) * follow(LEVEL_SMOOTHING);
        if counted.level > 0.0 {
            heard.towards += (counted.towards - heard.towards) * follow(PLACE_SMOOTHING);
            heard.middle += (counted.middle - heard.middle) * follow(PLACE_SMOOTHING);
            heard.height += (counted.height - heard.height) * follow(PLACE_SMOOTHING);
        }
        let crowns = wind.speed_at(&field, at + heard.middle) * crown_wind(heard.height);
        ear.wind[i] += (crowns - ear.wind[i]) * follow(WIND_SMOOTHING);
    }
    ear.canopy += (ear.counted.canopy - ear.canopy) * follow(LEVEL_SMOOTHING);
}

/// Sets each loop's gain from its plants and the wind in them.
fn mix_layers(
    ear: Option<Res<FoliageEar>>,
    rain: Option<Res<RainEar>>,
    foliage: Res<Foliage>,
    bank: Res<SoundBank>,
    layers: Query<(&Layer, &SampleEffects)>,
    mut volumes: Query<&mut VolumeNode>,
) {
    let Some(ear) = ear else {
        return;
    };
    for (layer, effects) in &layers {
        let weight = match *layer {
            Layer::Voice(voice, strong) => {
                let (breeze, gale) = voice.layers(ear.wind[voice.index()]);
                let wind = if strong { gale } else { breeze };
                ear.heard[voice.index()].level * voice.in_leaf(&foliage) * wind
            }
            Layer::RainOnLeaves => {
                // The crowns overhead are mostly broadleaf.
                ear.canopy
                    * Voice::Broadleaf.in_leaf(&foliage)
                    * rain.as_ref().map_or(0.0, |rain| surface_level(rain.rate))
            }
        };
        let volume = amplitude(weight * bank.gain(layer.sound()).amp());
        set_volume(&mut volumes, effects, volume);
    }
}

/// Keeps each voice's emitter towards its plants, and the rain on the
/// leaves overhead.
fn place_emitters(
    ear: Option<Res<FoliageEar>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut emitters: Query<(&Layer, &mut Transform)>,
) {
    let (Some(ear), Ok(camera)) = (ear, camera.single()) else {
        return;
    };
    let eye = camera.translation();
    for (layer, mut transform) in &mut emitters {
        transform.translation = match *layer {
            Layer::Voice(voice, _) => {
                let heard = ear.heard[voice.index()];
                // Crowns are overhead, reeds and weeds at the knee.
                let up = match voice {
                    Voice::Herbs => -1.0,
                    _ => (0.5 * heard.height).min(4.0),
                };
                eye + Vec3::new(heard.towards.x, 0.0, heard.towards.y) * EMITTER_METRES
                    + Vec3::Y * up
            }
            Layer::RainOnLeaves => eye + Vec3::Y * CANOPY_METRES,
        };
    }
}

/// Lets a tree near by creak, or its branches knock, now and then in
/// strong wind.
fn sound_timber(
    mut commands: Commands,
    time: Res<Time>,
    wind: Res<Wind>,
    field: Res<GustField>,
    bank: Res<SoundBank>,
    heightmap: Option<Res<Heightmap>>,
    ear: Option<ResMut<FoliageEar>>,
) {
    let Some(mut ear) = ear else {
        return;
    };
    let ear = &mut *ear;
    let dt = time.delta_secs();
    for creak in [true, false] {
        let (sound, least, share) = if creak {
            (CREAK, CREAK_HEIGHT, CREAK_AT)
        } else {
            (KNOCK, KNOCK_HEIGHT, KNOCK_AT)
        };
        let trees: Vec<(Vec2, f32)> = ear
            .counted
            .trees
            .iter()
            .copied()
            .filter(|(_, height)| *height >= least)
            .collect();
        let takes = if creak {
            ear.creaks.len()
        } else {
            ear.knocks.len()
        };
        if trees.is_empty() || takes == 0 {
            continue;
        }
        let tree = (ear.random() * trees.len() as f32) as usize;
        let (xz, height) = trees[tree.min(trees.len() - 1)];
        let speed = wind.speed_at(&field, xz) * crown_wind(height);
        let rates = timber_rates(speed);
        let rate = if creak { rates.0 } else { rates.1 };
        let next = if creak {
            &mut ear.next_creak
        } else {
            &mut ear.next_knock
        };
        if rate <= 0.0 {
            *next = 0.0;
            continue;
        }
        *next -= dt;
        if *next > 0.0 {
            continue;
        }
        let wait = ear.wait(1.0 / rate);
        let take = (ear.random() * takes as f32) as usize;
        let level = 0.5 + 0.5 * ear.random();
        let pitch = 0.92 + 0.16 * ear.random();
        let (next, take) = if creak {
            (&mut ear.next_creak, &ear.creaks[take.min(takes - 1)])
        } else {
            (&mut ear.next_knock, &ear.knocks[take.min(takes - 1)])
        };
        *next = wait;
        let ground = heightmap
            .as_ref()
            .map_or(0.0, |map| map.height_at(xz.x, xz.y));
        commands.spawn((
            Transform::from_translation(Vec3::new(xz.x, ground + share * height, xz.y)),
            WeatherSpatial,
            SamplePlayer::new(take.sample.clone())
                .with_volume(amplitude(level * bank.gain(sound).amp())),
            PlaybackSettings::default().with_speed(f64::from(pitch)),
            sample_effects![VolumeNode::default(), spatial_node()],
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plant(species: &'static str, x: f32, z: f32, crown: f32, height: f32) -> Placed {
        Placed {
            species,
            age: "mature",
            pick: 0,
            xz: Vec2::new(x, z),
            yaw: 0.0,
            scale: 1.0,
            crown,
            height,
            trunk: 0.2,
        }
    }

    /// Birches every 5 m over a square, those for which `keep` holds.
    fn wood(keep: impl Fn(Vec2) -> bool) -> Vec<Placed> {
        let mut plants = Vec::new();
        for x in -30..=30 {
            for z in -30..=30 {
                let xz = Vec2::new(x as f32, z as f32) * 5.0 + 2.5;
                if keep(xz) {
                    plants.push(plant("silver_birch", xz.x, xz.y, 3.0, 20.0));
                }
            }
        }
        plants
    }

    #[test]
    fn every_species_in_the_table_has_a_voice() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/models/vegetation/species");
        let mut count = 0;
        for entry in std::fs::read_dir(folder).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            let species = name.trim_end_matches(".ron");
            assert!(Voice::of(species).is_some(), "{species}");
            count += 1;
        }
        assert!(count >= 9);
    }

    #[test]
    fn a_wood_all_round_is_loud_and_has_no_side() {
        let plants = wood(|_| true);
        let heard = survey(plants.iter(), Vec2::ZERO).voices[Voice::Broadleaf.index()];
        assert!(heard.level > 0.95, "{}", heard.level);
        assert!(heard.towards.length() < 0.1, "{}", heard.towards);
        assert!((heard.height - 20.0).abs() < 1e-3);
        let none = survey(plants.iter(), Vec2::ZERO).voices[Voice::Pine.index()];
        assert_eq!(none, Heard::default());
    }

    #[test]
    fn a_treeline_is_quieter_and_heard_from_its_side() {
        let plants = wood(|xz| xz.x > 40.0);
        let heard = survey(plants.iter(), Vec2::ZERO).voices[Voice::Broadleaf.index()];
        assert!(heard.level > 0.1 && heard.level < 0.7, "{}", heard.level);
        assert!(heard.towards.x > 0.8, "{}", heard.towards);
        assert!(heard.middle.x > 40.0);
        // Nearer, it is louder.
        let nearer = survey(plants.iter(), Vec2::new(30.0, 0.0)).voices[0];
        assert!(nearer.level > heard.level);
    }

    #[test]
    fn one_tree_is_quiet_and_covers_only_what_is_under_it() {
        let plants = [plant("pedunculate_oak", 0.0, 0.0, 6.0, 22.0)];
        let under = survey(plants.iter(), Vec2::new(1.0, 0.0));
        assert_eq!(under.canopy, 1.0);
        assert_eq!(under.trees.len(), 1);
        let level = under.voices[Voice::Oak.index()].level;
        assert!(level > 0.3 && level < 0.9, "{level}");
        let beside = survey(plants.iter(), Vec2::new(12.0, 0.0));
        assert_eq!(beside.canopy, 0.0);
        assert!(beside.voices[Voice::Oak.index()].level < level);
        // Weeds give no cover and do not creak.
        let weeds = [plant("dead_weed", 0.0, 0.0, 0.3, 1.2)];
        let among = survey(weeds.iter(), Vec2::ZERO);
        assert_eq!(among.canopy, 0.0);
        assert!(among.trees.is_empty());
        assert!(among.voices[Voice::Herbs.index()].level > 0.2);
    }

    #[test]
    fn the_count_changes_smoothly_as_the_listener_walks() {
        let plants = wood(|xz| xz.x > 0.0);
        let mut previous = survey(plants.iter(), Vec2::new(-120.0, 0.0)).voices[0].level;
        assert_eq!(previous, 0.0);
        for step in 1..=480 {
            let at = Vec2::new(-120.0 + step as f32 * 0.5, 0.3);
            let level = survey(plants.iter(), at).voices[0].level;
            assert!(
                (level - previous).abs() < 0.05,
                "{at}: {previous} to {level}"
            );
            previous = level;
        }
        assert!(previous > 0.95);
    }

    #[test]
    fn the_index_finds_what_a_full_count_finds() {
        let plants = wood(|xz| xz.y > -20.0);
        let index = Index::of(&plants);
        let at = Vec2::new(13.0, -31.0);
        let full = survey(plants.iter(), at);
        let near = survey(index.near(&plants, at, 80.0), at);
        for (a, b) in full.voices.iter().zip(near.voices) {
            assert!((a.level - b.level).abs() < 1e-4);
            assert!((a.towards - b.towards).length() < 1e-3);
        }
        assert_eq!(full.canopy, near.canopy);
    }

    #[test]
    fn layers_are_silent_in_calm_and_cross_over_as_the_wind_rises() {
        for voice in Voice::ALL {
            assert_eq!(voice.layers(0.0), (0.0, 0.0));
            let mut previous = voice.layers(0.0);
            for step in 1..=2500 {
                let now = voice.layers(step as f32 * 0.01);
                assert!((now.0 - previous.0).abs() < 0.02, "{voice:?} {step}");
                assert!((now.1 - previous.1).abs() < 0.02, "{voice:?} {step}");
                previous = now;
            }
        }
        let (breeze, gale) = Voice::Broadleaf.layers(3.0);
        assert!(breeze > 0.9 && gale == 0.0);
        let (breeze, gale) = Voice::Broadleaf.layers(14.0);
        assert!(breeze == 0.0 && gale > 1.0);
        let (breeze, gale) = Voice::Pine.layers(14.0);
        assert!(breeze == 0.0 && gale > 1.0);
    }

    #[test]
    fn a_voice_is_as_loud_as_its_plants_have_leaves() {
        let mut foliage = Foliage::default();
        for voice in Voice::ALL {
            assert_eq!(voice.in_leaf(&foliage), 1.0);
        }
        for set in ["birch", "aspen", "alder", "willow"] {
            foliage.sets.entry(set.to_owned()).or_default().density = 0.0;
        }
        assert_eq!(Voice::Broadleaf.in_leaf(&foliage), BARE_LEVEL);
        assert_eq!(Voice::Pine.in_leaf(&foliage), 1.0);
        assert_eq!(Voice::Herbs.in_leaf(&foliage), 1.0);
        // Every set a voice names is a leaf set of the surfaces file.
        let sets = crate::world::vegetation::species::load_surfaces();
        for voice in Voice::ALL {
            for set in voice.leaf_sets() {
                assert!(sets.leaf.contains_key(*set), "{set}");
            }
        }
    }

    #[test]
    fn timber_sounds_only_in_strong_wind_at_the_crowns() {
        assert_eq!(timber_rates(5.0), (0.0, 0.0));
        let (creak, knock) = timber_rates(7.5);
        assert!(creak == 0.0 && knock > 0.0);
        let (creak, knock) = timber_rates(18.0);
        assert!((creak - 0.2).abs() < 1e-6 && (knock - 0.35).abs() < 1e-6);
        assert_eq!(crown_wind(2.0), 1.0);
        assert_eq!(crown_wind(0.5), 1.0);
        assert!((crown_wind(16.0) - 1.6).abs() < 1e-5);
    }
}
