/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a vehicle sounds like (handoff V9).
//!
//! Everything here is driven by the `audio` block of the vehicle's data
//! file (`vehicle::definition::audio`); a vehicle without one is silent.
//! It reads the vehicle's state and messages and changes nothing of it.
//!
//! - [`engine`], [`rolling`], [`cabin`]: the mix, as functions of
//!   numbers: the engine's loops by speed and load, the tyres' by ground,
//!   speed and slip, and what the cab does to both for the listener.
//! - This module: each frame, every vehicle within earshot says which
//!   loops it plays, how loud, at what pitch and through what low-pass
//!   ([`Mix`]).
//! - [`cues`]: the vehicle's messages, and what is seen of its panels,
//!   seats and wipers, as one-shots and held loops.
//! - [`voices`]: the [`Mix`] played through bevy_seedling: a voice for
//!   each loop that is heard, faded in and out and moved in the audio
//!   thread, and the one-shots with their takes varied.
//! - [`debug`]: the Vehicle tab's Sound page.
//!
//! See `docs/decisions/0050-vehicle-audio.md`.

pub mod cabin;
pub mod cues;
pub mod debug;
pub mod engine;
pub mod rolling;
#[cfg(test)]
mod tests;
pub mod voices;

use bevy::prelude::*;

use crate::{
    audio::{engine::Sound, weather::rain::CabCover},
    render::MainCamera,
    vehicle::{
        Definitions, EngineState, Panels, Parts, RunningGear, Vehicle, VehicleControls, VehicleDef,
        definition::{
            audio::{About, AudioDef, Class, Cue, Held, Shot, Variation},
            parts::Role,
            powertrain::Gear,
        },
        lod::LevelSystems,
        wear::WearState,
    },
    world::{terrain::Surface, wind::Wind},
};

use engine::{Running, amp, smoothstep};
use rolling::Rolling;

/// Everything that makes a vehicle's sound, in `Update` after the cab
/// has run, so that a relay's tick is asked for in the frame its lamp
/// changes.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VehicleSoundSystems;

/// Seconds a loop of the engine or the road takes to follow its gain.
const LAYER_FADE: f32 = 0.06;
/// A loop quieter than this is not asked for.
const SILENT: f32 = 1e-3;
/// Seconds the body's rattle takes to follow the wheels.
const RATTLE_FOLLOW: f32 = 0.15;
/// m/s²: what a wheel's load at rest is reckoned with.
const GRAVITY: f32 = 9.81;

/// One of a vehicle's loops.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    /// The engine's layer of this index, at the engine.
    Engine(usize),
    Overrun,
    /// The same from the exhaust.
    Exhaust(usize),
    ExhaustOverrun,
    StarterStrong,
    StarterWeak,
    /// An axle's tyres on one kind of ground, or sliding.
    Tyre {
        axle: usize,
        sound: &'static str,
    },
    Squeal,
    Rattle,
    Canvas,
    Held(Held),
}

/// A loop a vehicle plays this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loop {
    pub vehicle: Entity,
    pub layer: Layer,
    pub sound: Sound,
    pub class: Class,
    /// Where it comes from, in the world.
    pub at: Vec3,
    /// Metres at which it is at its own level.
    pub reference: f32,
    /// Its amplitude, before the sound's own playback gain.
    pub gain: f32,
    pub pitch: f32,
    pub cutoff_hz: f32,
    /// Seconds it takes to follow its gain, and to go when it is no
    /// longer asked for.
    pub fade_in: f32,
    pub fade_out: f32,
}

/// A one-shot a vehicle plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OneShot {
    pub vehicle: Entity,
    pub sound: Sound,
    pub class: Class,
    /// Where it comes from: in the vehicle's frame, and in the world as
    /// it was asked for.
    pub local: Vec3,
    pub at: Vec3,
    pub reference: f32,
    pub gain: f32,
    pub pitch: f32,
    pub cutoff_hz: f32,
    /// Seconds from now at which the take's loudest moment is wanted (a
    /// slam meeting the end of a door's travel); played at once without.
    pub lands_in: Option<f32>,
    pub variation: Variation,
}

/// What the vehicles play: the loops of this frame, and the one-shots
/// asked for and not yet taken by [`voices`].
#[derive(Resource, Clone, Debug, Default)]
pub struct Mix {
    pub loops: Vec<Loop>,
    pub shots: Vec<OneShot>,
}

/// Where the listener is.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Ear(pub Option<Vec3>);

/// A loop held on while something goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Holding {
    pub held: Held,
    /// Where, in the vehicle's frame.
    pub local: Vec3,
}

/// What a sounding vehicle remembers from frame to frame.
#[derive(Component, Clone, Debug, Default)]
pub struct Sounding {
    /// How far the listener is inside its cab, 0 to 1, eased.
    pub inside: f32,
    /// How open its cab is, 0 to 1.
    pub open: f32,
    /// Metres to the listener.
    pub distance: f32,
    /// The engine's loops, 0 (silent) to 1: they come in under the catch
    /// and go under the stop.
    pub alive: f32,
    since_start: f32,
    stalled: bool,
    throttle: f32,
    load: f32,
    wobble: f32,
    /// Seconds of misfire still to dip.
    misfire_left: f32,
    since_pop: f32,
    /// The gear last told of.
    gear: Gear,
    /// For each wheel: its load a frame ago as a share of its load at
    /// rest, its travel then, and the seconds since its last bump.
    wheels: Vec<(f32, f32, f32)>,
    travel_speed: f32,
    wiper_phase: f32,
    seats: Vec<bool>,
    /// For each panel, whether open was wanted a frame ago.
    panels: Vec<bool>,
    pub holding: Vec<Holding>,
    /// Not yet seen with its state: nothing is played for what it
    /// already was.
    fresh: bool,
}

impl Sounding {
    fn new() -> Self {
        Self {
            fresh: true,
            since_pop: f32::MAX,
            ..default()
        }
    }
}

/// A vehicle as a sound is placed on it and heard from it.
pub(super) struct Scene<'a> {
    pub entity: Entity,
    pub def: &'a VehicleDef,
    pub audio: &'a AudioDef,
    pub place: &'a GlobalTransform,
    pub ear: Option<Vec3>,
    pub inside: f32,
    pub open: f32,
}

/// A sound of a class at a place, as the listener has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placed {
    pub at: Vec3,
    pub reference: f32,
    pub gain: f32,
    pub cutoff_hz: f32,
}

/// What is left of a sound at a distance by its class's cut-off: all of
/// it up to nine tenths of the way, none at the cut-off.
pub fn carried(cut_off: f32, distance: f32) -> f32 {
    1.0 - smoothstep(0.9 * cut_off, cut_off, distance)
}

impl Scene<'_> {
    /// A sound of this class from `local` in the vehicle's frame; none
    /// with no listener, or beyond the class's cut-off.
    pub fn heard(&self, class: Class, local: Vec3) -> Option<Placed> {
        let at = self.place.transform_point(local);
        let distance = at.distance(self.ear?);
        let reach = self.audio.reach(class);
        let carried = carried(reach.cut_off, distance);
        if carried <= 0.0 {
            return None;
        }
        let heard = cabin::heard(&self.audio.cabin, class, self.inside, self.open);
        Some(Placed {
            at,
            reference: reach.reference,
            gain: heard.gain * carried,
            cutoff_hz: heard.cutoff_hz,
        })
    }

    pub fn sound(&self, id: &str) -> Sound {
        Sound::named(&self.audio.folder, id)
    }

    /// Asks for a one-shot, `gain` times as loud as the data has it.
    pub fn shot(&self, mix: &mut Mix, shot: &Shot, about: About, gain: f32, lands_in: Option<f32>) {
        let local = self.def.sound_place(&shot.at, about);
        let Some(placed) = self.heard(shot.class, local) else {
            return;
        };
        mix.shots.push(OneShot {
            vehicle: self.entity,
            sound: self.sound(&shot.sound),
            class: shot.class,
            local,
            at: placed.at,
            reference: placed.reference,
            gain: placed.gain * gain * amp(shot.gain_db),
            pitch: shot.pitch,
            cutoff_hz: placed.cutoff_hz,
            lands_in,
            variation: self.audio.variation,
        });
    }

    /// Asks for a loop this frame, if any of it is heard.
    #[allow(clippy::too_many_arguments)]
    pub fn looped(
        &self,
        mix: &mut Mix,
        layer: Layer,
        id: &str,
        class: Class,
        local: Vec3,
        (gain, pitch, cutoff_hz): (f32, f32, f32),
        (fade_in, fade_out): (f32, f32),
    ) {
        let Some(placed) = self.heard(class, local) else {
            return;
        };
        let gain = gain * placed.gain;
        if gain < SILENT {
            return;
        }
        mix.loops.push(Loop {
            vehicle: self.entity,
            layer,
            sound: self.sound(id),
            class,
            at: placed.at,
            reference: placed.reference,
            gain,
            pitch,
            cutoff_hz: cutoff_hz.min(placed.cutoff_hz),
            fade_in,
            fade_out,
        });
    }
}

/// The name a surface has in the data.
pub fn surface_name(surface: Surface) -> &'static str {
    match surface {
        Surface::Tarmac => "Tarmac",
        Surface::Gravel => "Gravel",
        Surface::Grass => "Grass",
        Surface::Mud => "Mud",
        Surface::Sand => "Sand",
        Surface::Snow => "Snow",
        Surface::Water => "Water",
    }
}

pub(super) fn build(app: &mut App) {
    build_mix(app);
    voices::build(app);
    app.add_systems(Update, hear.before(VehicleSoundSystems));
}

/// The mix without the playing of it: what the tests run.
pub(super) fn build_mix(app: &mut App) {
    cues::register(app);
    app.init_resource::<Mix>()
        .init_resource::<Ear>()
        .init_resource::<CabCover>()
        .init_resource::<debug::Desk>()
        .configure_sets(
            Update,
            VehicleSoundSystems
                .after(LevelSystems)
                .run_if(resource_exists::<Definitions>),
        )
        .add_systems(
            Update,
            (
                attend,
                listen,
                (
                    cues::powertrain_said,
                    cues::cab_said,
                    cues::body_said,
                    cues::work_said,
                )
                    .chain(),
                mix,
                cues::watch,
            )
                .chain()
                .in_set(VehicleSoundSystems),
        );
}

/// The listener is the main camera.
fn hear(cameras: Query<&GlobalTransform, With<MainCamera>>, mut ear: ResMut<Ear>) {
    let at = cameras.iter().next().map(GlobalTransform::translation);
    ear.set_if_neq(Ear(at));
}

/// Every vehicle whose definition has an `audio` block sounds.
fn attend(
    mut commands: Commands,
    defs: Res<Definitions>,
    new: Query<(Entity, &Vehicle), Without<Sounding>>,
) {
    for (entity, vehicle) in &new {
        if defs.get(vehicle.def).audio.is_some() {
            commands.entity(entity).insert(Sounding::new());
        }
    }
}

/// Where the listener is to each vehicle: how far, how far inside its
/// cab, and how open that is. A listener in a cab with its top on is
/// under cover from the rain.
fn listen(
    time: Res<Time>,
    defs: Res<Definitions>,
    ear: Res<Ear>,
    mut cover: ResMut<CabCover>,
    mut vehicles: Query<(&Vehicle, &GlobalTransform, &mut Sounding, Option<&Panels>)>,
) {
    let dt = time.delta_secs();
    let mut covered = 0.0f32;
    for (vehicle, place, mut sounding, panels) in &mut vehicles {
        let def = defs.get(vehicle.def);
        let (Some(audio), Some(ear)) = (&def.audio, ear.0) else {
            continue;
        };
        let cabin = &audio.cabin;
        sounding.distance = place.translation().distance(ear);
        let local = place.affine().inverse().transform_point3(ear);
        let target = cabin::inside(cabin, local);
        let step = dt / cabin.ease_s.max(1e-3);
        sounding.inside += (target - sounding.inside).clamp(-step, step);
        sounding.open = cabin::openness(
            cabin,
            |id| {
                let panel = def.panels.iter().position(|panel| panel.id == id);
                panel
                    .zip(panels)
                    .map_or(0.0, |(panel, panels)| panels.fraction(panel))
            },
            audio.soft_top,
        );
        if audio.soft_top {
            covered = covered.max(sounding.inside);
        }
    }
    cover.set_if_neq(CabCover(covered));
}

type Sounds<'a> = (
    Entity,
    &'a Vehicle,
    &'a GlobalTransform,
    &'a mut Sounding,
    Option<&'a EngineState>,
    Option<&'a WearState>,
    Option<&'a RunningGear>,
    Option<&'a VehicleControls>,
    Option<&'a Parts>,
);

/// The loops of every vehicle within earshot, and the bumps of its
/// wheels.
fn mix(
    time: Res<Time>,
    defs: Res<Definitions>,
    ear: Res<Ear>,
    wind: Option<Res<Wind>>,
    mut mix: ResMut<Mix>,
    mut vehicles: Query<Sounds>,
) {
    let dt = time.delta_secs();
    let wind = wind.map_or(0.0, |wind| wind.velocity().length());
    mix.loops.clear();
    for (entity, vehicle, place, mut sounding, state, wear, gear, controls, parts) in &mut vehicles
    {
        let def = defs.get(vehicle.def);
        let Some(audio) = &def.audio else {
            continue;
        };
        let running = state.is_some_and(|state| state.running);
        if sounding.fresh || ear.0.is_none() || sounding.distance > audio.furthest() {
            // Out of earshot, or new: it is as it is when it is next
            // heard, with nothing played for how it came to be so.
            sounding.alive = f32::from(u8::from(running));
            sounding.since_start = f32::MAX;
            if let Some(state) = state {
                sounding.gear = state.gear;
                sounding.throttle = state.throttle;
                sounding.load = state.load;
            }
            sounding.wheels.clear();
            if ear.0.is_none() || sounding.distance > audio.furthest() {
                continue;
            }
        }
        let scene = Scene {
            entity,
            def,
            audio,
            place,
            ear: ear.0,
            inside: sounding.inside,
            open: sounding.open,
        };
        if let Some(state) = state {
            engine_loops(&scene, &mut mix, &mut sounding, state, wear, dt);
        }
        if let Some(gear) = gear {
            let brake = controls.map_or(0.0, |controls| controls.brake);
            road_loops(
                &scene,
                &mut mix,
                &mut sounding,
                gear,
                parts,
                (brake, wind),
                dt,
            );
        }
        if let Some(steam) = wear.map(|wear| wear.steam).filter(|steam| *steam > 0.0)
            && let Some(held) = audio.held.get(&Held::Steam)
        {
            scene.looped(
                &mut mix,
                Layer::Held(Held::Steam),
                &held.sound,
                held.class,
                def.sound_place(&held.at, About::default()),
                (steam.min(1.0) * amp(held.gain_db), 1.0, cabin::OPEN_HZ),
                held.fade,
            );
        }
        for holding in &sounding.holding {
            let Some(held) = audio.held.get(&holding.held) else {
                continue;
            };
            scene.looped(
                &mut mix,
                Layer::Held(holding.held),
                &held.sound,
                held.class,
                holding.local,
                (amp(held.gain_db), 1.0, cabin::OPEN_HZ),
                held.fade,
            );
        }
    }
}

/// The engine's loops and the starter's.
fn engine_loops(
    scene: &Scene,
    mix: &mut Mix,
    sounding: &mut Sounding,
    state: &EngineState,
    wear: Option<&WearState>,
    dt: f32,
) {
    let sound = &scene.audio.engine;
    if state.running {
        sounding.stalled = false;
        sounding.since_start = (sounding.since_start + dt).min(f32::MAX);
        if sounding.since_start >= sound.catch_delay_s {
            sounding.alive = (sounding.alive + dt / sound.catch_s.max(1e-3)).min(1.0);
        }
    } else {
        sounding.since_start = 0.0;
        let fall = if sounding.stalled {
            sound.stall_s
        } else {
            sound.stop_s
        };
        sounding.alive = (sounding.alive - dt / fall.max(1e-3)).max(0.0);
    }
    let follow = 1.0 - (-dt / sound.smooth_s.max(1e-3)).exp();
    sounding.throttle += (state.throttle - sounding.throttle) * follow;
    sounding.load += (state.load - sounding.load) * follow;
    sounding.since_pop = (sounding.since_pop + dt).min(f32::MAX);
    sounding.wobble = (sounding.wobble + dt * sound.wobble_hz).rem_euclid(1_000.0);
    let missing = sounding.misfire_left > 0.0;
    sounding.misfire_left = (sounding.misfire_left - dt).max(0.0);

    let bay = scene.def.sound_place(&sound.at, About::default());
    let pipe = scene.def.sound_place(&sound.exhaust, About::default());
    if sounding.alive > 0.0 {
        let coupled = if state.gear == Gear::Neutral {
            0.0
        } else {
            state.clutch
        };
        let mixed = engine::mix(
            sound,
            &Running {
                rpm: state.rpm,
                throttle: sounding.throttle,
                load: sounding.load,
                coupled,
            },
        );
        let roughness = wear.map_or(0.0, |wear| wear.roughness);
        let (wander, sag) = engine::wobble(sound, roughness, sounding.wobble);
        let dip = if missing { sound.misfire_gain } else { 1.0 };
        let level = mixed.level * sounding.alive * dip;
        let share = sound.exhaust_share.clamp(0.0, 1.0);
        let (front, back) = ((1.0 - share).sqrt(), share.sqrt());
        let fades = (LAYER_FADE, LAYER_FADE);
        let mut play = |at: Layer, behind: Layer, id: &str, gain: f32, pitch: f32| {
            let tone = (pitch, mixed.cutoff_hz);
            let class = Class::Engine;
            scene.looped(
                mix,
                at,
                id,
                class,
                bay,
                (gain * front, tone.0, tone.1),
                fades,
            );
            scene.looped(
                mix,
                behind,
                id,
                class,
                pipe,
                (gain * back, tone.0, tone.1),
                fades,
            );
        };
        for (index, (layer, &(gain, pitch))) in sound.layers.iter().zip(&mixed.layers).enumerate() {
            // The idle is what a worn engine does not hold.
            let (wander, sag) = if index == 0 {
                (wander, sag)
            } else {
                (1.0, 1.0)
            };
            play(
                Layer::Engine(index),
                Layer::Exhaust(index),
                &layer.sound,
                gain * level * sag,
                pitch * wander,
            );
        }
        let (gain, pitch) = mixed.overrun;
        play(
            Layer::Overrun,
            Layer::ExhaustOverrun,
            &sound.overrun.sound,
            gain * level,
            pitch,
        );
    }

    let starter = &scene.audio.starter;
    let speed = wear.map_or(1.0, |wear| wear.starter_speed);
    if state.cranking && speed > 0.0 {
        let (strong, weak, pitch) = engine::starter(starter, speed);
        let at = scene.def.sound_place(&starter.at, About::default());
        let fades = (starter.fade_s, starter.fade_s);
        let tone = |gain: f32| (gain, pitch, cabin::OPEN_HZ);
        let class = Class::Engine;
        scene.looped(
            mix,
            Layer::StarterStrong,
            &starter.strong,
            class,
            at,
            tone(strong),
            fades,
        );
        scene.looped(
            mix,
            Layer::StarterWeak,
            &starter.weak,
            class,
            at,
            tone(weak),
            fades,
        );
    }
}

/// The tyres' loops, the brakes' squeal, the body's rattle, the canvas,
/// and a bump for each wheel that comes up hard.
fn road_loops(
    scene: &Scene,
    mix: &mut Mix,
    sounding: &mut Sounding,
    gear: &RunningGear,
    parts: Option<&Parts>,
    (brake, wind): (f32, f32),
    dt: f32,
) {
    let (def, audio) = (scene.def, scene.audio);
    let sound = &audio.rolling;
    let Some(chassis) = &def.chassis else {
        return;
    };
    let count = gear.wheels.len().max(1);
    let rest = def.mass_kg * GRAVITY / count as f32;
    let axle_of = |wheel: usize| {
        chassis
            .axles
            .iter()
            .position(|axle| axle.left == wheel || axle.right == wheel)
            .unwrap_or(0)
    };
    let flat = |wheel: usize| {
        let slot = def.fittings.as_ref().and_then(|fittings| {
            fittings
                .slots
                .iter()
                .position(|slot| slot.role == Role::Wheel(wheel))
        });
        slot.zip(parts)
            .and_then(|(slot, parts)| parts.slots.get(slot)?.as_ref())
            .is_some_and(|fit| fit.flat())
    };
    let wheels: Vec<Rolling> = gear
        .wheels
        .iter()
        .enumerate()
        .map(|(index, wheel)| {
            let axle = axle_of(index);
            let ground = chassis.tyres.grip(wheel.surface.unwrap_or_default());
            let grip = chassis
                .axles
                .get(axle)
                .map_or(*ground, |axle| axle.grip(ground));
            let peak = |curve: &crate::vehicle::definition::chassis::Curve| {
                (curve.peak / curve.stiffness.max(1e-6)).max(1e-4)
            };
            let along = wheel.spin * def.wheels.radius - gear.speed;
            let across = gear.speed * wheel.slip_angle.sin();
            Rolling {
                axle,
                down: wheel.fitted && wheel.grounded,
                surface: wheel.surface.map(surface_name),
                roll: (wheel.spin * def.wheels.radius).abs(),
                slide: along.hypot(across),
                load: wheel.load / rest,
                slip: (wheel.slip_ratio.abs() / peak(&grip.long))
                    .max(wheel.slip_angle.abs() / peak(&grip.lat)),
                flat: flat(index),
            }
        })
        .collect();
    let per_axle: Vec<usize> = (0..chassis.axles.len())
        .map(|axle| (0..count).filter(|&wheel| axle_of(wheel) == axle).count())
        .collect();
    let axle_at = |axle: usize| {
        let centres = &def.rig.wheel_centres;
        let of: Vec<Vec3> = (0..centres.len())
            .filter(|&wheel| axle_of(wheel) == axle)
            .map(|wheel| centres[wheel])
            .collect();
        of.iter().sum::<Vec3>() / of.len().max(1) as f32
    };
    let fades = (LAYER_FADE, LAYER_FADE);
    for tyre in rolling::tyres(sound, &wheels, &per_axle) {
        scene.looped(
            mix,
            Layer::Tyre {
                axle: tyre.axle,
                sound: scene.sound(tyre.sound).id,
            },
            tyre.sound,
            Class::Rolling,
            axle_at(tyre.axle),
            (tyre.gain, tyre.pitch, cabin::OPEN_HZ),
            fades,
        );
    }
    scene.looped(
        mix,
        Layer::Squeal,
        &sound.squeal,
        Class::Rolling,
        axle_at(0),
        (
            rolling::squeal(sound, gear.speed, brake),
            1.0,
            cabin::OPEN_HZ,
        ),
        fades,
    );

    // How fast the wheels move up and down, and how rough the ground
    // under them is.
    sounding
        .wheels
        .resize(gear.wheels.len(), (1.0, 0.0, f32::MAX));
    let (mut moved, mut rough, mut down) = (0.0, 0.0, 0.0f32);
    for (index, (wheel, rolls)) in gear.wheels.iter().zip(&wheels).enumerate() {
        let (last_load, last_travel, since) = &mut sounding.wheels[index];
        *since = (*since + dt).min(f32::MAX);
        if rolls.down {
            down += 1.0;
            moved += (wheel.travel - *last_travel).abs() / dt.max(1e-4);
            let name = rolls.surface.unwrap_or(&sound.unknown);
            rough += audio.surface(name).map_or(0.0, |surface| surface.rough);
            if let Some(gain) = rolling::bump(sound, rolls.load)
                && *last_load < sound.bump_load.0
                && *since >= sound.bump_every_s
                && !sounding.fresh
                && let Some(shot) = audio.cues.get(&Cue::Bump)
            {
                *since = 0.0;
                let about = About {
                    wheel: Some(index),
                    ..default()
                };
                scene.shot(mix, shot, about, gain, None);
            }
        }
        *last_load = rolls.load;
        *last_travel = wheel.travel;
    }
    let (moved, rough) = if down > 0.0 && !sounding.fresh {
        (moved / down, rough / down)
    } else {
        (0.0, 0.0)
    };
    let follow = 1.0 - (-dt / RATTLE_FOLLOW).exp();
    sounding.travel_speed += (moved - sounding.travel_speed) * follow;
    scene.looped(
        mix,
        Layer::Rattle,
        &sound.rattle,
        Class::Body,
        def.sound_place(&sound.rattle_at, About::default()),
        (
            rolling::rattle(sound, sounding.travel_speed, gear.speed, rough),
            1.0,
            cabin::OPEN_HZ,
        ),
        fades,
    );
    if audio.soft_top {
        scene.looped(
            mix,
            Layer::Canvas,
            &sound.canvas,
            Class::Body,
            def.sound_place(&sound.canvas_at, About::default()),
            (
                rolling::canvas(sound, gear.speed, wind),
                1.0,
                cabin::OPEN_HZ,
            ),
            fades,
        );
    }
}
