/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The audio engine: bevy_seedling (Firewheel) with Bevy's own audio left
//! out (docs/decisions/0012-audio-engine.md).
//!
//! Routing:
//!
//! ```text
//! AmbienceBeds  ─┐
//! AmbienceSpatial┴► AmbienceUnder ─► AmbienceBus ─┐
//! WeatherBeds   ─┐                                │
//! WeatherSpatial ┴► WeatherUnder ─┬► WeatherBus ──┼► WorldBus
//! WeatherThunder ─────────────────┘               │
//! EffectsSpatial ──────────────────► EffectsBus ──┘
//! VehicleVoices ───────────────────────┘ │
//! WeaponVoices ─► WeaponBus ─► limiter ──┘
//!
//! WorldBus ─┬► (in air) ────────────────┬► MainBus
//!           └► low-pass ─► (in water) ──┘
//! ```
//!
//! From the world's bus the sound goes on as it is, or, while the camera
//! is under water (`world::water::Submerged`), through a low-pass: one of
//! the two ways is shut.
//!
//! The two "under" nodes hold everything but the thunder down by
//! [`Ducking`] while a peal is loud: thunder is far louder than rain and
//! wind, but its recordings already peak at full scale, so the room is
//! made below it.
//!
//! Beds are non-spatial loops (a stereo field around the listener); their
//! pools give every sample a volume node so it can be faded. Spatial pools
//! add a spatial node: distance attenuation (inverse distance, 1 m
//! reference), air absorption (a low-pass falling with distance) and
//! panning, heard from the listener on the main camera. Mono sounds are
//! placed this way; stereo ones keep their width.
//!
//! Every volume change is smoothed: buses over [`BUS_SMOOTH_SECONDS`],
//! sample volumes by the nodes' own smoothing and by the callers, which
//! move gains a little each frame. Nothing is ever switched on or off at
//! full level.

pub mod bank;
pub mod crossfade;
pub mod vary;

use bevy::{ecs::component::Mutable, prelude::*};
use bevy_seedling::{
    firewheel::{
        dsp::distance_attenuation::DistanceAttenuation,
        nodes::fast_filters::lowpass::FastLowpassNode,
    },
    prelude::*,
};

use crate::{app::Play, core::Settings, render::MainCamera, world::water::Submerged};

pub use bank::{Sound, SoundBank, Take, UsedSounds};
pub use crossfade::ladder_weights;
pub use vary::{Variation, amp};

/// Seconds a bus takes to follow a volume setting.
pub const BUS_SMOOTH_SECONDS: f32 = 0.3;
/// Distance (m) at which a spatial sound is at its own level; it falls
/// 6 dB per doubling beyond.
pub const REFERENCE_DISTANCE: f32 = 1.0;
/// Air absorption: the high frequencies fall away with distance, to a
/// low-pass at [`FAR_CUTOFF_HZ`] by [`MAX_MUFFLE_DISTANCE`] (about what
/// a kilometre of autumn air does to a sound).
const DISTANCE_MUFFLE: f32 = 1.0;
const MAX_MUFFLE_DISTANCE: f32 = 1_000.0;
const FAR_CUTOFF_HZ: f32 = 2_000.0;

const PERCEPTUAL: PerceptualVolume = PerceptualVolume::new();

#[derive(NodeLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct AmbienceBus;

#[derive(NodeLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct WeatherBus;

#[derive(NodeLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct EffectsBus;

/// Where the three buses meet, on the way to the master bus.
#[derive(NodeLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct WorldBus;

/// The two ways from [`WorldBus`] to the master bus.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum HeardThrough {
    Air,
    Water,
}

/// With the ears under water only the low end of the world is left: the
/// cutoff of the low-pass, Hz, and the seconds the change takes.
const UNDER_WATER_CUTOFF_HZ: f32 = 450.0;
const WATER_SMOOTH_SECONDS: f32 = 0.12;

/// What the ambience, and the weather but for thunder, pass through on
/// the way to their buses: held down under loud thunder.
#[derive(NodeLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct AmbienceUnder;

#[derive(NodeLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct WeatherUnder;

/// Marks the nodes that follow [`Ducking`].
#[derive(Component, Clone, Copy, Debug)]
struct Ducked;

/// How far the sounds under the thunder are held down now, dB (0 or
/// more). Written by whatever is loud (`audio::weather::thunder`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Ducking {
    pub decibels: f32,
}

/// Seconds the ducked nodes take to follow a change, and the change (dB)
/// below which they are left alone.
const DUCK_SMOOTH_SECONDS: f32 = 0.12;
const DUCK_STEP: f32 = 0.1;

/// Non-spatial ambience loops.
#[derive(PoolLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct AmbienceBeds;

/// Placed ambience sounds (distant birds, dogs).
#[derive(PoolLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct AmbienceSpatial;

/// Non-spatial weather loops.
#[derive(PoolLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct WeatherBeds;

/// Placed weather sounds (wind from upwind, gusts arriving).
#[derive(PoolLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct WeatherSpatial;

/// Thunder, placed in the direction of its flash.
#[derive(PoolLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct WeatherThunder;

/// Placed effects (footsteps and the like, later stages).
#[derive(PoolLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct EffectsSpatial;

/// What a vehicle plays (handoff V9): each voice through its own volume,
/// low-pass (the cab between it and the listener, the engine's load) and
/// place.
#[derive(PoolLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct VehicleVoices;

/// The most voices the vehicles have at once: five jeeps running close
/// by are about sixty.
const VEHICLE_VOICES: usize = 96;

/// What a weapon plays (handoff W7): each voice through a volume, a
/// low-pass and a place of its own, as the vehicles' are.
#[derive(PoolLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct WeaponVoices;

/// Where the weapons' voices meet. A close shot peaks over full scale
/// (`assets/data/audio_levels.ron`), so the bus ends in a limiter: the
/// shot is held under full scale here, and not by the master's limiter,
/// which would pull the whole world down with it.
#[derive(NodeLabel, PartialEq, Eq, Debug, Hash, Clone)]
pub struct WeaponBus;

/// The weapons' pool: `weapon_audio.ron` holds them to fewer voices than
/// this, and some of those are on their way out.
const WEAPON_VOICES: usize = 48;
/// The weapons' limiter: seconds to come down on a peak (it looks that
/// far ahead) and to let go, and how far under full scale it holds, dB.
const WEAPON_LIMIT_ATTACK: f32 = 0.002;
const WEAPON_LIMIT_RELEASE: f32 = 0.12;
pub const WEAPON_LIMIT_HEADROOM_DB: f32 = 1.0;

/// Where the listener is: the main camera.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Ear(pub Option<Vec3>);

/// Which bus a volume setting drives.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Bus {
    Ambience,
    Weather,
    Effects,
}

pub(super) fn build(app: &mut App) {
    app.add_plugins(SeedlingPlugins)
        .insert_resource(SoundBank::load())
        .init_resource::<UsedSounds>()
        .init_resource::<Ducking>()
        .init_resource::<Ear>()
        .add_systems(Startup, (spawn_buses, bank::report_missing))
        .add_systems(PreUpdate, hear)
        .add_systems(
            Update,
            (
                attach_listener,
                follow_volumes,
                duck,
                hear_through_water.run_if(resource_changed::<Submerged>),
            ),
        );
}

/// A volume from a raw amplitude factor (1 is unity gain).
/// `Volume::Linear` is a fader position whose square is the amplitude.
pub fn amplitude(amp: f32) -> Volume {
    Volume::Linear(amp.max(0.0).sqrt())
}

/// The effect of a sample that a query of one kind of node matches.
///
/// Use this and not bevy_seedling 0.9.0's `get_effect_mut`, which fails
/// with `MatchedMultiple` for every sample that has more than one effect
/// of any kind: it counts the sample's effects, not those the query
/// matches (Bevy 0.20's `iter_many_unique` yields every entity it is
/// given). A voice with a volume, a low-pass and a spatial node was
/// therefore never given its volume (handoff VT1c).
pub fn effect_mut<'a, T: Component<Mutability = Mutable>>(
    nodes: &'a mut Query<&mut T>,
    effects: &SampleEffects,
) -> Option<Mut<'a, T>> {
    nodes.iter_many_unique_mut(effects.iter()).matched().next()
}

/// Sets a sample's volume effect, leaving it untouched (and unmarked)
/// when the change is inaudible. The node smooths the step.
pub fn set_volume(volumes: &mut Query<&mut VolumeNode>, effects: &SampleEffects, volume: Volume) {
    if let Some(mut node) = effect_mut(volumes, effects)
        && (node.volume.amp() - volume.amp()).abs() > 1e-5
    {
        node.volume = volume;
    }
}

/// The spatial node every placed sound starts from.
pub fn spatial_node() -> SpatialBasicNode {
    SpatialBasicNode {
        distance_attenuation: DistanceAttenuation {
            reference_distance: REFERENCE_DISTANCE,
            distance_muffle_factor: DISTANCE_MUFFLE,
            max_muffle_distance: MAX_MUFFLE_DISTANCE,
            max_distance_muffle_cutoff_hz: FAR_CUTOFF_HZ,
            ..default()
        },
        ..default()
    }
}

fn bus_node(volume: f32) -> VolumeNode {
    VolumeNode {
        volume: PERCEPTUAL.perceptual_to_volume(volume),
        smooth_seconds: BUS_SMOOTH_SECONDS,
        ..default()
    }
}

fn spawn_buses(mut commands: Commands, settings: Res<Settings>) {
    let _span = crate::core::profile::span("audio::engine::spawn_buses");
    let audio = &settings.audio;
    // The world's sound reaches the master bus one of two ways: as it is,
    // or through water (a low-pass). One of the two is shut.
    let way = |open: bool| VolumeNode {
        volume: amplitude(if open { 1.0 } else { 0.0 }),
        smooth_seconds: WATER_SMOOTH_SECONDS,
        ..default()
    };
    let in_air = commands
        .spawn((way(true), HeardThrough::Air))
        .connect(MainBus)
        .head();
    let in_water = commands
        .spawn((way(false), HeardThrough::Water))
        .connect(MainBus)
        .head();
    let muffled = commands
        .spawn(FastLowpassNode::<2>::from_cutoff_hz(UNDER_WATER_CUTOFF_HZ))
        .connect(in_water)
        .head();
    commands
        .spawn((VolumeNode::default(), WorldBus))
        .connect(in_air)
        .connect(muffled);
    commands
        .spawn((bus_node(audio.ambience), AmbienceBus, Bus::Ambience))
        .connect(WorldBus);
    commands
        .spawn((bus_node(audio.weather), WeatherBus, Bus::Weather))
        .connect(WorldBus);
    commands
        .spawn((bus_node(audio.effects), EffectsBus, Bus::Effects))
        .connect(WorldBus);

    let under = || VolumeNode {
        smooth_seconds: DUCK_SMOOTH_SECONDS,
        ..default()
    };
    commands
        .spawn((under(), AmbienceUnder, Ducked))
        .connect(AmbienceBus);
    commands
        .spawn((under(), WeatherUnder, Ducked))
        .connect(WeatherBus);

    commands
        .spawn((
            SamplerPool(AmbienceBeds),
            sample_effects![VolumeNode::default()],
        ))
        .connect(AmbienceUnder);
    commands
        .spawn((
            SamplerPool(AmbienceSpatial),
            sample_effects![VolumeNode::default(), spatial_node()],
        ))
        .connect(AmbienceUnder);
    commands
        .spawn((
            SamplerPool(WeatherBeds),
            sample_effects![VolumeNode::default()],
        ))
        .connect(WeatherUnder);
    commands
        .spawn((
            SamplerPool(WeatherSpatial),
            sample_effects![VolumeNode::default(), spatial_node()],
        ))
        .connect(WeatherUnder);
    commands
        .spawn((
            SamplerPool(WeatherThunder),
            sample_effects![VolumeNode::default(), spatial_node()],
        ))
        .connect(WeatherBus);
    commands
        .spawn((
            SamplerPool(EffectsSpatial),
            sample_effects![VolumeNode::default(), spatial_node()],
        ))
        .connect(EffectsBus);
    commands.spawn(vehicle_pool()).connect(EffectsBus);
    commands
        .spawn((VolumeNode::default(), WeaponBus))
        .chain_node((
            LimiterNode::new(WEAPON_LIMIT_ATTACK, WEAPON_LIMIT_RELEASE),
            LimiterConfig {
                headroom: Volume::Decibels(WEAPON_LIMIT_HEADROOM_DB),
                ..default()
            },
        ))
        .connect(EffectsBus);
    commands.spawn(weapon_pool()).connect(WeaponBus);
}

/// The weapons' pool: the vehicles' chain of effects.
fn weapon_pool() -> impl Bundle {
    (
        SamplerPool(WeaponVoices),
        PoolSize(8..=WEAPON_VOICES),
        sample_effects![
            VolumeNode::default(),
            FastLowpassNode::<2>::default(),
            spatial_node()
        ],
    )
}

/// The vehicles' pool: every voice through a volume, a low-pass and a
/// place of its own.
fn vehicle_pool() -> impl Bundle {
    (
        SamplerPool(VehicleVoices),
        PoolSize(8..=VEHICLE_VOICES),
        sample_effects![
            VolumeNode::default(),
            FastLowpassNode::<2>::default(),
            spatial_node()
        ],
    )
}

/// The engine with no sound card and no buses: the library's graph on
/// its mock backend and the vehicles' pool on the main bus, for the
/// tests that play what the vehicles ask for.
#[cfg(test)]
pub(crate) fn build_mock(app: &mut App) {
    app.add_plugins((
        bevy_seedling::SeedlingCorePlugin,
        bevy_seedling::platform::mock::MockBackendPlugin,
    ))
    .insert_resource(SoundBank::load())
    .add_systems(Startup, |mut commands: Commands| {
        commands.spawn(vehicle_pool());
    });
}

/// The listener is the main camera.
fn hear(cameras: Query<&GlobalTransform, With<MainCamera>>, mut ear: ResMut<Ear>) {
    let at = cameras.iter().next().map(GlobalTransform::translation);
    ear.set_if_neq(Ear(at));
}

/// Hears the world from the main camera.
fn attach_listener(
    mut commands: Commands,
    cameras: Query<Entity, (With<MainCamera>, Without<SpatialListener3D>)>,
) {
    for camera in &cameras {
        commands.entity(camera).insert(SpatialListener3D);
    }
}

/// Under water the world is heard through it (`world::water::Submerged`).
fn hear_through_water(
    submerged: Res<Submerged>,
    mut ways: Query<(&HeardThrough, &mut VolumeNode)>,
) {
    for (way, mut node) in &mut ways {
        let open = (*way == HeardThrough::Water) == submerged.under();
        let volume = amplitude(if open { 1.0 } else { 0.0 });
        if (node.volume.amp() - volume.amp()).abs() > 1e-5 {
            node.volume = volume;
        }
    }
}

/// Holds the sounds under the thunder down by [`Ducking`].
fn duck(ducking: Res<Ducking>, mut nodes: Query<&mut VolumeNode, With<Ducked>>) {
    let decibels = -ducking.decibels.max(0.0);
    for mut node in &mut nodes {
        if (node.volume.decibels() - decibels).abs() >= DUCK_STEP
            || (decibels == 0.0 && node.volume.decibels() != 0.0)
        {
            node.volume = Volume::Decibels(decibels);
        }
    }
}

/// Follows the volume settings, smoothly (the bus nodes smooth the step).
/// Writes only on a change, so the nodes are not marked changed each frame.
///
/// Until play begins the master bus is shut: the world's sound starts
/// behind the loading screen and is heard, faded in, as the screen lifts.
fn follow_volumes(
    settings: Res<Settings>,
    play: Play,
    mut master: Query<&mut VolumeNode, With<MainBus>>,
    mut buses: Query<(&Bus, &mut VolumeNode), Without<MainBus>>,
) {
    let audio = &settings.audio;
    let master_volume = if play.begun() {
        PERCEPTUAL.perceptual_to_volume(audio.master)
    } else {
        Volume::SILENT
    };
    for mut node in &mut master {
        if node.volume != master_volume {
            node.smooth_seconds = BUS_SMOOTH_SECONDS;
            node.volume = master_volume;
        }
    }
    for (bus, mut node) in &mut buses {
        let level = match bus {
            Bus::Ambience => audio.ambience,
            Bus::Weather => audio.weather,
            Bus::Effects => audio.effects,
        };
        let volume = PERCEPTUAL.perceptual_to_volume(level);
        if node.volume != volume {
            node.volume = volume;
        }
    }
}
