/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The [`Mix`] played through bevy_seedling.
//!
//! A loop that is asked for gets a voice in the vehicles' pool: spawned
//! silent, faded up by its volume node, and kept at the gain, pitch,
//! low-pass and place the mix asks for each frame. The volume and the
//! low-pass smooth their changes in the audio thread, and the pitch is
//! given as a ramp over the frame, so nothing steps. A loop no longer
//! asked for fades and its voice is given back; a silent layer costs
//! nothing.
//!
//! A one-shot has only one to three takes, so each playing is varied:
//! a take other than the last one, at a pitch and a gain a little either
//! side of its own.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy_seedling::prelude::*;

use crate::{
    audio::engine::{Sound, SoundBank, Take, VehicleVoices, amplitude, effect_mut, spatial_node},
    vehicle::{Definitions, definition::audio::Variation},
};

use super::{Layer, Loop, Mix, OneShot, VehicleSoundSystems, debug::Desk, engine::amp};

/// Seconds a voice lingers after its fade before it is given back.
const LINGER: f32 = 0.25;
/// The least seconds a voice takes to follow its gain: no clicks.
const LEAST_FADE: f32 = 0.02;
/// Changes of pitch and of the low-pass smaller than these are not sent.
const PITCH_STEP: f32 = 5e-4;
const CUTOFF_STEP: f32 = 0.01;
/// The longest a frame's ramp of pitch is, seconds.
const LONGEST_RAMP: f32 = 0.05;
/// Loops start somewhere in their first seconds, so that two voices of
/// one loop (the tyres of two axles) are not the same sound twice.
const START_WITHIN: f32 = 2.0;

/// A loop's voice.
#[derive(Component, Clone, Copy, Debug)]
struct Voice {
    vehicle: Entity,
    layer: Layer,
    sound: Sound,
    /// The pitch last sent.
    pitch: f32,
    fade_out: f32,
    /// Seconds since it was last asked for.
    unasked: f32,
}

/// A one-shot's voice, carried along with its vehicle.
#[derive(Component, Clone, Copy, Debug)]
struct Riding {
    vehicle: Entity,
    local: Vec3,
}

/// The vehicles' sounds as loaded, and what waits to be played.
#[derive(Resource, Default)]
pub struct Samples {
    loops: HashMap<Sound, Handle<AudioSample>>,
    takes: HashMap<Sound, Vec<Take>>,
    /// The take each one-shot last played.
    last: HashMap<Sound, usize>,
    /// One-shots that wait for their moment: seconds to go, what, which
    /// take.
    waiting: Vec<(f32, OneShot, usize)>,
    /// The voice spawned for each loop: a loop never has a second one,
    /// whatever becomes of the first (handoff VT1c).
    spawned: HashMap<(Entity, Layer), Entity>,
    /// A voice that [`play`] could not work was said once.
    said_deaf: bool,
    rng: u64,
}

pub(super) fn build(app: &mut App) {
    app.insert_resource(Samples {
        rng: 0x2545_f491_4f6c_dd1d,
        ..default()
    })
    .add_systems(Startup, preload)
    .add_systems(Update, play.after(VehicleSoundSystems));
}

/// The playing without the loading: nothing is found and nothing plays.
#[cfg(test)]
pub(super) fn build_silent(app: &mut App) {
    app.init_resource::<Samples>()
        .add_systems(Update, play.after(VehicleSoundSystems));
}

/// A number from 0 up to 1.
fn chance(rng: &mut u64) -> f32 {
    // xorshift64*
    *rng ^= *rng >> 12;
    *rng ^= *rng << 25;
    *rng ^= *rng >> 27;
    ((rng.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40) as f32) / (1u64 << 24) as f32
}

/// Which of `count` takes to play: any but the last one played.
pub fn pick(count: usize, last: Option<usize>, rng: &mut u64) -> usize {
    match (count, last) {
        (0 | 1, _) => 0,
        (_, Some(last)) if last < count => {
            let other = (chance(rng) * (count - 1) as f32) as usize;
            let other = other.min(count - 2);
            if other >= last { other + 1 } else { other }
        }
        _ => ((chance(rng) * count as f32) as usize).min(count - 1),
    }
}

/// What this playing's pitch and amplitude are multiplied by.
pub fn varied(variation: Variation, rng: &mut u64) -> (f32, f32) {
    let pitch = 1.0 + variation.pitch * (2.0 * chance(rng) - 1.0);
    let gain = amp(variation.gain_db * (2.0 * chance(rng) - 1.0));
    (pitch, gain)
}

/// Loads every sound the definitions name, and says once which are not
/// built: those stay silent.
fn preload(
    defs: Option<Res<Definitions>>,
    bank: Res<SoundBank>,
    assets: Res<AssetServer>,
    mut samples: ResMut<Samples>,
) {
    let _span = crate::core::profile::span("audio::vehicle::voices::preload");
    let Some(defs) = defs else {
        return;
    };
    let mut missing: Vec<&str> = Vec::new();
    for (_, def) in defs.iter() {
        let Some(audio) = &def.audio else {
            continue;
        };
        for id in audio.sounds() {
            let sound = Sound::named(&audio.folder, id);
            if samples.loops.contains_key(&sound) || samples.takes.contains_key(&sound) {
                continue;
            }
            if let Some(sample) = bank.looped(&assets, sound) {
                samples.loops.insert(sound, sample);
                continue;
            }
            let takes = bank.takes(&assets, sound);
            if takes.is_empty() {
                missing.push(sound.id);
            } else {
                samples.takes.insert(sound, takes);
            }
        }
    }
    if !missing.is_empty() {
        missing.sort_unstable();
        missing.dedup();
        warn!(
            "audio: {} vehicle sounds are not built and stay silent ({}); build them with \
             tools/fetch_audio, tools/prep_audio and tools/make_loop",
            missing.len(),
            missing.join(", ")
        );
    }
}

fn spatial(reference: f32) -> SpatialBasicNode {
    let mut spatial = spatial_node();
    spatial.distance_attenuation.reference_distance = reference;
    spatial
}

type Voices<'a> = (
    Entity,
    &'a mut Voice,
    &'a mut Transform,
    &'a SampleEffects,
    &'a PlaybackSettings,
    &'a mut AudioEvents,
);

/// Plays what the mix asks for.
#[allow(clippy::too_many_arguments)]
fn play(
    mut commands: Commands,
    time: Res<Time>,
    bank: Res<SoundBank>,
    mut mix: ResMut<Mix>,
    mut samples: ResMut<Samples>,
    mut desk: ResMut<Desk>,
    places: Query<&GlobalTransform>,
    mut voices: Query<Voices>,
    alive: Query<(), With<Voice>>,
    mut riders: Query<(&Riding, &mut Transform), Without<Voice>>,
    mut volumes: Query<&mut VolumeNode>,
    mut filters: Query<&mut FastLowpassNode<2>>,
) {
    let dt = time.delta_secs();
    let samples = &mut *samples;
    let level = |desk: &Desk, sound: Sound, gain: f32| {
        if desk.audible(sound.id) {
            gain * bank.gain(sound).amp()
        } else {
            0.0
        }
    };

    let mut asked: HashMap<(Entity, Layer), Loop> = mix
        .loops
        .iter()
        .map(|asked| ((asked.vehicle, asked.layer), *asked))
        .collect();
    let mut playing = 0;
    for (entity, mut voice, mut transform, effects, settings, mut events) in &mut voices {
        playing += 1;
        let wanted = asked
            .remove(&(voice.vehicle, voice.layer))
            .filter(|wanted| wanted.sound == voice.sound);
        let Some(wanted) = wanted else {
            // Faded, then given back.
            if voice.unasked == 0.0
                && let Some(mut node) = effect_mut(&mut volumes, effects)
            {
                node.smooth_seconds = voice.fade_out.max(LEAST_FADE);
                node.volume = Volume::SILENT;
            }
            voice.unasked += dt;
            if voice.unasked > voice.fade_out + LINGER {
                commands.entity(entity).despawn();
            }
            continue;
        };
        voice.unasked = 0.0;
        voice.fade_out = wanted.fade_out;
        transform.translation = wanted.at;
        // Not `get_effect_mut`: see `audio::engine::effect_mut`. With it
        // no loop of a vehicle was ever faded up (handoff VT1c).
        if let Some(mut node) = effect_mut(&mut volumes, effects) {
            let volume = amplitude(level(&desk, wanted.sound, wanted.gain));
            let fade = wanted.fade_in.max(LEAST_FADE);
            if node.smooth_seconds != fade {
                node.smooth_seconds = fade;
            }
            if (node.volume.amp() - volume.amp()).abs() > 1e-5 {
                node.volume = volume;
            }
        }
        if let Some(mut node) = effect_mut(&mut filters, effects)
            && (node.cutoff_hz / wanted.cutoff_hz - 1.0).abs() > CUTOFF_STEP
        {
            node.cutoff_hz = wanted.cutoff_hz;
        }
        if (voice.pitch - wanted.pitch).abs() > PITCH_STEP {
            voice.pitch = wanted.pitch;
            settings.speed_to(
                f64::from(wanted.pitch),
                DurationSeconds(f64::from(dt.clamp(1e-3, LONGEST_RAMP))),
                &mut events,
            );
        }
    }
    // A voice for each loop that has none: silent now, faded up from the
    // next frame. A loop whose voice is there but was not found above
    // has lost something `play` needs (the library gives every sample
    // player its `AudioEvents`): it is said once and no second voice is
    // spawned on top of it, which would fill the pool with silent ones.
    samples.spawned.retain(|_, voice| alive.contains(*voice));
    for wanted in asked.into_values() {
        let Some(sample) = samples.loops.get(&wanted.sound) else {
            continue;
        };
        let key = (wanted.vehicle, wanted.layer);
        if samples.spawned.contains_key(&key) {
            if !std::mem::replace(&mut samples.said_deaf, true) {
                error!(
                    "audio: the voice of {} ({:?}) cannot be worked: it stays as it is",
                    wanted.sound.id, wanted.layer
                );
            }
            continue;
        }
        playing += 1;
        let from = chance(&mut samples.rng) * START_WITHIN;
        let voice = commands.spawn((
            Voice {
                vehicle: wanted.vehicle,
                layer: wanted.layer,
                sound: wanted.sound,
                pitch: wanted.pitch,
                fade_out: wanted.fade_out,
                unasked: 0.0,
            },
            Transform::from_translation(wanted.at),
            VehicleVoices,
            SamplePlayer::new(sample.clone()).looping(),
            PlaybackSettings {
                play_from: PlayFrom::Seconds(f64::from(from)),
                speed: f64::from(wanted.pitch),
                ..default()
            },
            sample_effects![
                VolumeNode {
                    volume: Volume::SILENT,
                    smooth_seconds: wanted.fade_in.max(LEAST_FADE),
                    ..default()
                },
                FastLowpassNode::<2>::from_cutoff_hz(wanted.cutoff_hz),
                spatial(wanted.reference)
            ],
        ));
        samples.spawned.insert(key, voice.id());
    }

    // The one-shots: a take for each, and its moment.
    for shot in mix.shots.drain(..) {
        let Some(takes) = samples.takes.get(&shot.sound) else {
            continue;
        };
        let last = samples.last.get(&shot.sound).copied();
        let take = pick(takes.len(), last, &mut samples.rng);
        samples.last.insert(shot.sound, take);
        let wait = shot.lands_in.map_or(0.0, |lands_in| {
            (lands_in - takes[take].peak_seconds).max(0.0)
        });
        samples.waiting.push((wait, shot, take));
    }
    let mut due = Vec::new();
    samples.waiting.retain_mut(|(wait, shot, take)| {
        if *wait > 0.0 {
            *wait -= dt;
            return true;
        }
        due.push((*shot, *take));
        false
    });
    for (shot, take) in due {
        let Some(take) = samples
            .takes
            .get(&shot.sound)
            .and_then(|takes| takes.get(take))
        else {
            continue;
        };
        let (pitch, gain) = varied(shot.variation, &mut samples.rng);
        let at = places
            .get(shot.vehicle)
            .map_or(shot.at, |place| place.transform_point(shot.local));
        commands.spawn((
            Riding {
                vehicle: shot.vehicle,
                local: shot.local,
            },
            Transform::from_translation(at),
            VehicleVoices,
            SamplePlayer::new(take.sample.clone()).with_volume(amplitude(level(
                &desk,
                shot.sound,
                shot.gain * gain,
            ))),
            PlaybackSettings::default().with_speed(f64::from(shot.pitch * pitch)),
            sample_effects![
                VolumeNode::default(),
                FastLowpassNode::<2>::from_cutoff_hz(shot.cutoff_hz),
                spatial(shot.reference)
            ],
        ));
    }
    for (riding, mut transform) in &mut riders {
        playing += 1;
        if let Ok(place) = places.get(riding.vehicle) {
            transform.translation = place.transform_point(riding.local);
        }
    }

    desk.voices = playing;
    if std::mem::take(&mut desk.watching) {
        desk.layers.clone_from(&mix.loops);
    }
}

#[cfg(test)]
mod tests {
    use std::{num::NonZeroU32, time::Duration};

    use bevy_seedling::pool::Sampler;

    use super::*;
    use crate::vehicle::definition::audio::{Class, Held};

    /// Three seconds of a 110 Hz tone on two channels: a loop to play
    /// where the real one is not built.
    fn tone() -> AudioSample {
        let frames = 3 * 48_000;
        let channel: Vec<f32> = (0..frames)
            .map(|at| 0.2 * (at as f32 * 110.0 * std::f32::consts::TAU / 48_000.0).sin())
            .collect();
        AudioSample::new(
            vec![channel.clone(), channel],
            NonZeroU32::new(48_000).unwrap(),
        )
    }

    /// The real `play` on the library's graph with no sound card (handoff
    /// VT1c; Cody heard no loop of any vehicle). The jeep's engine, a
    /// tyre loop, the starter and the horn are asked for every frame for
    /// three seconds, their pitch moving as an engine's does: each has
    /// one voice and only one, the voice has what `play` works it by,
    /// its volume is up, and its sampler is turning the loop.
    #[test]
    fn every_loop_asked_for_has_one_voice_that_plays() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin));
        crate::audio::engine::build_mock(&mut app);
        app.init_resource::<Mix>()
            .init_resource::<Desk>()
            .insert_resource(Samples {
                rng: 0x2545_f491_4f6c_dd1d,
                ..default()
            })
            .add_systems(Update, play);
        app.finish();
        app.cleanup();
        app.update();

        let defs = Definitions::load();
        let def = defs.get(defs.find("uaz469").expect("uaz469 is defined"));
        let audio = def.audio.as_ref().expect("the jeep sounds");
        let tyres = audio
            .rolling
            .surfaces
            .values()
            .next()
            .expect("a surface")
            .sound
            .as_str();
        let horn = audio.held.get(&Held::Horn).expect("a horn").sound.as_str();
        let vehicle = app.world_mut().spawn_empty().id();
        let asked = [
            (Layer::Engine(0), audio.engine.layers[0].sound.as_str()),
            (
                Layer::Tyre {
                    axle: 0,
                    sound: "tyres",
                },
                tyres,
            ),
            (Layer::StarterStrong, audio.starter.strong.as_str()),
            (Layer::Held(Held::Horn), horn),
        ]
        .map(|(layer, id)| (layer, Sound::named(&audio.folder, id)));
        // The real loop where it is built, a tone where it is not.
        let mut real = 0;
        for (_, sound) in asked {
            let world = app.world_mut();
            let built = {
                let bank = world.resource::<SoundBank>();
                bank.looped(world.resource::<AssetServer>(), sound)
            };
            real += usize::from(built.is_some());
            let sample =
                built.unwrap_or_else(|| world.resource_mut::<Assets<AudioSample>>().add(tone()));
            world.resource_mut::<Samples>().loops.insert(sound, sample);
        }
        for _ in 0..2_000 {
            let world = app.world();
            let assets = world.resource::<Assets<AudioSample>>();
            let samples = world.resource::<Samples>();
            if samples
                .loops
                .values()
                .all(|loaded| assets.get(loaded).is_some())
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
            app.update();
        }

        let mut most = 0;
        let frames = 180;
        for frame in 0..frames {
            let pitch = 1.0 + 0.2 * (frame as f32 * 0.1).sin();
            let loops = asked
                .iter()
                .map(|&(layer, sound)| Loop {
                    vehicle,
                    layer,
                    sound,
                    class: Class::Engine,
                    at: Vec3::new(0.0, 0.0, -3.0),
                    reference: 3.0,
                    gain: 0.5,
                    pitch,
                    cutoff_hz: 8_000.0,
                    fade_in: 0.1,
                    fade_out: 0.3,
                })
                .collect();
            app.world_mut().resource_mut::<Mix>().loops = loops;
            std::thread::sleep(Duration::from_millis(16));
            app.update();
            let world = app.world_mut();
            most = most.max(world.query::<&Voice>().iter(world).count());
        }

        let world = app.world_mut();
        let mut found = world.query::<(
            &Voice,
            Has<AudioEvents>,
            &SampleEffects,
            Option<&Sampler>,
            &PlaybackSettings,
        )>();
        let voices: Vec<_> = found
            .iter(world)
            .map(|(voice, events, effects, sampler, settings)| {
                (
                    *voice,
                    events,
                    effects.iter().collect::<Vec<Entity>>(),
                    sampler.map(|sampler| {
                        (
                            sampler.is_playing(),
                            sampler.try_playhead_seconds().map(|at| at.0),
                        )
                    }),
                    settings.speed,
                )
            })
            .collect();
        let mut volumes = world.query::<&VolumeNode>();
        println!(
            "voices: {} of {} asked ({real} real loops), {most} at the most, desk {}",
            voices.len(),
            asked.len(),
            world.resource::<Desk>().voices
        );
        for (voice, events, effects, sampler, speed) in &voices {
            let volume = effects
                .iter()
                .find_map(|&effect| volumes.get(world, effect).ok())
                .map(|node| node.volume.amp());
            println!(
                "  {:?} {}: events {events}, volume {volume:?}, sampler {sampler:?}, speed {speed:.3}",
                voice.layer, voice.sound.id
            );
        }
        assert_eq!(voices.len(), asked.len(), "one voice for each loop");
        assert_eq!(most, asked.len(), "never a second voice for a loop");
        for (voice, events, effects, sampler, _) in &voices {
            let id = voice.sound.id;
            assert!(*events, "{id}: no AudioEvents");
            let volume = effects
                .iter()
                .find_map(|&effect| volumes.get(world, effect).ok())
                .map_or(0.0, |node| node.volume.amp());
            assert!(volume > 0.1, "{id}: its volume is {volume}");
            let (playing, playhead) = sampler.unwrap_or_else(|| panic!("{id}: no sampler"));
            assert!(playing, "{id}: its sampler does not play");
            assert!(
                playhead.is_some_and(|at| at > 0.5),
                "{id}: its playhead is at {playhead:?}"
            );
        }
        assert_eq!(world.resource::<Desk>().voices, asked.len());
    }

    /// With two or three takes the same one is never played twice
    /// running, and every take gets played.
    #[test]
    fn a_take_is_never_played_twice_running() {
        let mut rng = 0x1234_5678_9abc_def1;
        for count in [2, 3] {
            let mut last = None;
            let mut played = vec![0; count];
            for _ in 0..500 {
                let take = pick(count, last, &mut rng);
                assert!(take < count);
                assert_ne!(Some(take), last, "{count} takes");
                played[take] += 1;
                last = Some(take);
            }
            assert!(played.iter().all(|times| *times > 100), "{played:?}");
        }
        assert_eq!(pick(1, Some(0), &mut rng), 0);
        assert_eq!(pick(0, None, &mut rng), 0);
    }

    /// Pitch within 4 % and gain within 1.5 dB either side, and spread
    /// over both.
    #[test]
    fn each_playing_is_varied_within_its_bounds() {
        let variation = Variation {
            pitch: 0.04,
            gain_db: 1.5,
        };
        let mut rng = 0x1234_5678_9abc_def1;
        let (mut low, mut high) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for _ in 0..2_000 {
            let (pitch, gain) = varied(variation, &mut rng);
            assert!((0.96..=1.04).contains(&pitch), "{pitch}");
            let db = 20.0 * gain.log10();
            assert!((-1.5..=1.5).contains(&db), "{db}");
            low = (low.0.min(pitch), low.1.min(db));
            high = (high.0.max(pitch), high.1.max(db));
        }
        assert!(low.0 < 0.965 && high.0 > 1.035, "{low:?} to {high:?}");
        assert!(low.1 < -1.3 && high.1 > 1.3, "{low:?} to {high:?}");
    }
}
