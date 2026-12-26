/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The [`Book`]'s orders played through bevy_seedling.
//!
//! Every sound of a weapon is a one-shot: a voice in the weapons' pool
//! with a volume, a low-pass and a place of its own, as a vehicle's are.
//! An order comes a little before its moment and the audio thread
//! starts the sample at the moment itself, so a run of shots is as even
//! as the weapon fires it and not as the frames fall. A voice that is
//! told to go has its volume brought down and is then given back.
//!
//! A sound whose files are not built is counted by the book as the list
//! has it (takes, seconds) and is not played: said once, at startup.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy_seedling::prelude::*;

use crate::audio::engine::{
    Ear, Sound, SoundBank, Take, WeaponVoices, amplitude, effect_mut, spatial_node,
};

use super::{
    WeaponAudio, WeaponSoundSystems,
    book::{Book, Order, Play},
};

/// The least seconds a voice takes to follow its gain: no clicks.
const LEAST_FADE: f32 = 0.02;
/// Seconds a voice lingers after its fade before it is given back.
const LINGER: f32 = 0.05;

/// A voice, by its name in the book.
#[derive(Component, Clone, Copy, Debug)]
struct Playing(u32);

/// A voice that starts silent: its volume goes up from the next frame.
#[derive(Component, Clone, Copy, Debug)]
struct Rising;

/// A voice that has been told to go, and the seconds it still has.
#[derive(Component, Clone, Copy, Debug)]
struct Going(f32);

/// The weapons' sounds as loaded.
#[derive(Resource, Default)]
pub struct Samples {
    takes: HashMap<Sound, Vec<Take>>,
    /// The IDs in the list that have no files.
    pub missing: Vec<&'static str>,
}

impl Samples {
    /// What a sound has to play: its takes and the longest of them, or
    /// what the list asked for where it is not built.
    pub fn of(&self, tuning: &WeaponAudio, sound: Sound) -> (usize, f32) {
        match self.takes.get(&sound) {
            Some(takes) => (
                takes.len(),
                takes.iter().map(|take| take.seconds).fold(0.0, f32::max),
            ),
            None => (tuning.takes(sound.id), tuning.seconds(sound.id)),
        }
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Samples>()
        .add_systems(Startup, preload)
        .add_systems(Update, play.after(WeaponSoundSystems));
}

/// Loads every sound in the list, and says once which are not built and
/// which messages nothing sends yet.
fn preload(
    tuning: Res<WeaponAudio>,
    bank: Res<SoundBank>,
    assets: Res<AssetServer>,
    mut samples: ResMut<Samples>,
) {
    let _span = crate::core::profile::span("audio::weapon::voices::preload");
    let mut ids: Vec<&String> = tuning.sounds.keys().collect();
    ids.sort_unstable();
    for id in ids {
        let Some(sound) = tuning.sound(id) else {
            continue;
        };
        let takes = bank.takes(&assets, sound);
        if takes.is_empty() {
            samples.missing.push(sound.id);
        } else {
            samples.takes.insert(sound, takes);
        }
    }
    if !samples.missing.is_empty() {
        warn!(
            "audio: {} weapon sounds are not built and stay silent ({}); build them with \
             tools/fetch_audio --takes and tools/prep_audio --stage 207",
            samples.missing.len(),
            samples.missing.join(", ")
        );
    }
    let waiting: Vec<&str> = super::data::Cue::WAITING
        .iter()
        .map(|(message, _)| *message)
        .collect();
    info!(
        "audio: weapon sounds wait for messages nothing sends yet ({})",
        waiting.join(", ")
    );
}

fn spatial(reference: f32) -> SpatialBasicNode {
    let mut spatial = spatial_node();
    spatial.distance_attenuation.reference_distance = reference;
    spatial
}

type Voices<'a> = (
    Entity,
    &'a Playing,
    &'a SampleEffects,
    Option<&'a mut Going>,
    Has<Rising>,
);

/// Gives the book's orders of this frame to the audio engine.
#[allow(clippy::too_many_arguments)]
fn play(
    mut commands: Commands,
    time: Res<Time>,
    clock: Option<Res<Time<Audio>>>,
    (tuning, bank, samples): (Res<WeaponAudio>, Res<SoundBank>, Res<Samples>),
    ear: Res<Ear>,
    mut book: ResMut<Book>,
    mut voices: Query<Voices>,
    mut volumes: Query<&mut VolumeNode>,
) {
    let dt = time.delta_secs();
    for (entity, _, effects, going, rising) in &mut voices {
        if let Some(mut going) = going {
            going.0 -= dt;
            if going.0 <= 0.0 {
                commands.entity(entity).despawn();
            }
        } else if rising && let Some(mut node) = effect_mut(&mut volumes, effects) {
            node.volume = Volume::default();
            commands.entity(entity).remove::<Rising>();
        }
    }
    let library = |sound: Sound| samples.of(&tuning, sound);
    for order in book.step(time.elapsed_secs(), &tuning.mix, &library) {
        match order {
            Order::Fade { key, seconds } => {
                let Some((entity, _, effects, going, _)) =
                    voices.iter_mut().find(|voice| voice.1.0 == key)
                else {
                    continue;
                };
                if going.is_some() {
                    continue;
                }
                let seconds = seconds.max(LEAST_FADE);
                if let Some(mut node) = effect_mut(&mut volumes, effects) {
                    node.smooth_seconds = seconds;
                    node.volume = Volume::SILENT;
                }
                commands
                    .entity(entity)
                    .remove::<Rising>()
                    .insert(Going(seconds + LINGER));
            }
            Order::Play(order) => start(
                &mut commands,
                clock.as_deref(),
                &bank,
                &samples,
                &ear,
                order,
            ),
        }
    }
}

/// Starts one voice.
fn start(
    commands: &mut Commands,
    clock: Option<&Time<Audio>>,
    bank: &SoundBank,
    samples: &Samples,
    ear: &Ear,
    order: Play,
) {
    let ask = order.ask;
    let Some(take) = samples
        .takes
        .get(&ask.sound)
        .and_then(|takes| takes.get(order.take))
    else {
        return;
    };
    // A sound without a place is at the listener.
    let at = ask.at.or(ear.0).unwrap_or(Vec3::ZERO);
    let rises = order.fade_in > 0.0;
    let mut voice = commands.spawn((
        Playing(order.key),
        Transform::from_translation(at),
        WeaponVoices,
        SamplePlayer::new(take.sample.clone())
            .with_volume(amplitude(order.gain * bank.gain(ask.sound).amp())),
        sample_effects![
            VolumeNode {
                volume: if rises {
                    Volume::SILENT
                } else {
                    Volume::default()
                },
                smooth_seconds: order.fade_in.max(LEAST_FADE),
                ..default()
            },
            FastLowpassNode::<2>::from_cutoff_hz(ask.cutoff_hz),
            spatial(ask.reference)
        ],
    ));
    if rises {
        voice.insert(Rising);
    }
    let settings = PlaybackSettings::default().with_speed(f64::from(order.pitch));
    match clock {
        // Started by the audio thread's clock, at its moment.
        Some(clock) if order.lead > 0.0 => {
            let settings = settings.with_playback(false);
            let mut events = AudioEvents::new(clock);
            settings.play_at(
                None,
                clock.delay(DurationSeconds(f64::from(order.lead))),
                &mut events,
            );
            voice.insert((settings, events));
        }
        _ => {
            voice.insert(settings);
        }
    }
}
