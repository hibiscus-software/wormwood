/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The exhaust (handoff V10, step 1): from the end of the tailpipe a
//! faint haze while the engine runs, white vapour from a cold engine or
//! in cold air, blue-grey smoke from a worn one (`WearState.smoke`),
//! thicker under load, a puff at a start and at a foot put down, and a
//! flash and a puff at a backfire. It leaves with the vehicle's speed
//! and the gas's own and then takes the wind's: it trails behind a
//! moving vehicle and rises from one that stands.

use bevy::prelude::*;

use super::{
    EffectsState, Emit, Forced, Form, Kind, Scene, Seen, Sky, Switches, VehicleEffects, block, due,
    quad, smooth, velocity,
};
use crate::{
    effects::{
        pool::{Frames, Particle},
        rgb,
        sheet::glow,
    },
    vehicle::{
        definition::{
            Definitions,
            effects::{EffectsDef, ExhaustDef, Look, xyz},
        },
        powertrain::{Backfire, EngineStarted},
    },
};

/// The engine, as the exhaust shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Running {
    pub running: bool,
    pub rpm: f32,
    pub load: f32,
    pub throttle: f32,
    /// Coolant, degrees Celsius.
    pub coolant_c: f32,
    /// `WearState.smoke`.
    pub smoke: f32,
}

/// The end of the pipe in the world, the way it points, and how the
/// vehicle moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pipe {
    pub at: Vec3,
    pub way: Vec3,
    pub carried: Vec3,
}

/// How much of the white vapour shows, 0 to 1: all of it with the
/// engine or the air cold enough.
pub fn cold(def: &ExhaustDef, coolant_c: f32, air_c: f32) -> f32 {
    let engine = ((def.cold_c.0 - coolant_c) / def.cold_c.1).clamp(0.0, 1.0);
    let air = ((def.cold_air_c.0 - air_c) / def.cold_air_c.1).clamp(0.0, 1.0);
    engine.max(air)
}

/// How far up its speed the engine is, 0 (idle and below) to 1.
fn revs(def: &ExhaustDef, rpm: f32) -> f32 {
    (rpm / def.full_rpm).clamp(0.0, 1.0)
}

fn send(look: &Look, form: Form, pipe: &Pipe, speed: f32, out: &mut Emit) -> Particle {
    quad(
        look,
        form,
        pipe.at,
        pipe.way,
        pipe.carried + pipe.way * speed,
        out.dice,
    )
}

/// What comes out of the pipe in `dt` seconds.
#[allow(clippy::too_many_arguments)]
pub fn stream(
    def: &ExhaustDef,
    engine: &Running,
    pipe: &Pipe,
    air_c: f32,
    scale: f32,
    carry: &mut [f32; Kind::COUNT],
    dt: f32,
    out: &mut Emit,
) {
    if !engine.running {
        return;
    }
    let revs = revs(def, engine.rpm);
    let rate = (def.rate.0 + (def.rate.1 - def.rate.0) * revs) * scale;
    let speed = def.speed_ms.0 + (def.speed_ms.1 - def.speed_ms.0) * revs;
    let load = engine.load.clamp(0.0, 1.0);

    out.strength(Kind::Haze, 1.0);
    for _ in 0..due(&mut carry[Kind::Haze.index()], rate, dt) {
        let particle = send(&def.haze, Form::Smoke, pipe, speed, out);
        out.dust(Kind::Haze, particle);
    }

    let vapour = cold(def, engine.coolant_c, air_c);
    out.strength(Kind::Vapour, vapour);
    for _ in 0..due(&mut carry[Kind::Vapour.index()], rate * vapour, dt) {
        let mut particle = send(&def.vapour, Form::Smoke, pipe, speed, out);
        particle.alpha *= vapour;
        out.dust(Kind::Vapour, particle);
    }

    let smoke = engine.smoke.clamp(0.0, 1.0) * (def.smoke_idle + (1.0 - def.smoke_idle) * load);
    out.strength(Kind::Smoke, smoke);
    for _ in 0..due(&mut carry[Kind::Smoke.index()], rate * smoke.sqrt(), dt) {
        let mut particle = send(&def.smoke, Form::Smoke, pipe, speed, out);
        particle.alpha *= smoke.sqrt();
        out.dust(Kind::Smoke, particle);
    }

    let soot = if def.fuel.alpha > 0.0 {
        smooth(def.fuel.from_load, 1.0, load)
    } else {
        0.0
    };
    out.strength(Kind::Soot, soot);
    for _ in 0..due(&mut carry[Kind::Soot.index()], rate * soot, dt) {
        let look = Look {
            colour: def.fuel.colour,
            alpha: def.fuel.alpha * soot,
            ..def.smoke
        };
        let particle = send(&look, Form::Smoke, pipe, speed, out);
        out.dust(Kind::Soot, particle);
    }
}

/// A puff of `quads` quads: a start, a foot put down.
pub fn puff(def: &ExhaustDef, pipe: &Pipe, quads: u32, out: &mut Emit) {
    out.strength(Kind::Puff, 1.0);
    for _ in 0..quads {
        let particle = send(&def.puff, Form::Smoke, pipe, def.speed_ms.1, out);
        out.dust(Kind::Puff, particle);
    }
}

/// Whether the throttle has been opened sharply enough for a puff.
pub fn opened(def: &ExhaustDef, was: f32, now: f32, dt: f32) -> bool {
    dt > 0.0 && (now - was) / dt >= def.puff_opening
}

/// A backfire: a flash at the pipe's end and a puff. Gives the light it
/// wants: where, lumens, metres and colour.
pub fn backfire(def: &ExhaustDef, pipe: &Pipe, out: &mut Emit) -> Option<(Vec3, f32, f32, Vec3)> {
    // An engine without one: a diesel.
    let of = def.backfire.as_ref()?;
    if !out.on.on(Kind::Backfire) {
        return None;
    }
    out.strength(Kind::Backfire, 1.0);
    let width = of.flash_m * out.dice.about(0.3);
    let flash = Particle {
        at: pipe.at + pipe.way * width * 0.4,
        velocity: pipe.carried,
        life: of.life_s,
        size: (width, width * 1.3),
        roll: out.dice.roll() * std::f32::consts::TAU,
        colour: rgb(of.colour) * of.brightness * out.dice.about(0.3),
        fade: 0.5,
        frames: Frames {
            first: glow::BALL.first + out.dice.pick(glow::BALL.count),
            frames: 1,
        },
        ..default()
    };
    out.glow(Kind::Backfire, flash);
    for _ in 0..of.puff_quads {
        let particle = send(&def.puff, Form::Smoke, pipe, def.speed_ms.1, out);
        out.dust(Kind::Backfire, particle);
    }
    Some((
        pipe.at + pipe.way * 0.1,
        of.lumens,
        of.range_m,
        rgb(of.colour),
    ))
}

/// The pipe of a vehicle that is at `placed`.
pub fn pipe_of(
    def: &crate::vehicle::definition::VehicleDef,
    exhaust: &ExhaustDef,
    placed: &GlobalTransform,
    carried: Vec3,
) -> Pipe {
    let affine = placed.affine();
    Pipe {
        at: affine.transform_point3(EffectsDef::point(def, &exhaust.pipe)),
        way: affine
            .transform_vector3(xyz(exhaust.way))
            .normalize_or(Vec3::Z),
        carried,
    }
}

pub(super) fn run(
    time: Res<Time>,
    defs: Res<Definitions>,
    (scene, switches, forced): (Res<Scene>, Res<Switches>, Res<Forced>),
    sky: Sky,
    mut effects: ResMut<VehicleEffects>,
    mut vehicles: Query<(Seen, &mut EffectsState)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let mut out = effects.emit(&switches);
    for ((_, vehicle, placed, moving, gear, engine, wear, ..), mut state) in &mut vehicles {
        let (Some((def, block)), Some(engine)) = (block(&defs, vehicle), engine) else {
            continue;
        };
        let exhaust = &block.exhaust;
        let throttle_was = std::mem::replace(&mut state.throttle_was, engine.throttle);
        state.puff_wait = (state.puff_wait - dt).max(0.0);
        if !state.within {
            continue;
        }
        let pipe = pipe_of(def, exhaust, placed, velocity(placed, moving, gear));
        let seen = Running {
            running: engine.running,
            rpm: engine.rpm,
            load: engine.load,
            throttle: engine.throttle,
            coolant_c: if forced.cold {
                exhaust.cold_c.0 - exhaust.cold_c.1
            } else {
                engine.temperature
            },
            smoke: forced
                .smoke
                .unwrap_or_else(|| wear.map_or(0.0, |wear| wear.smoke)),
        };
        let air = sky.air(pipe.at.y);
        stream(
            exhaust,
            &seen,
            &pipe,
            air.temperature,
            scene.scale,
            &mut state.carry,
            dt,
            &mut out,
        );
        if seen.running
            && state.puff_wait <= 0.0
            && opened(exhaust, throttle_was, engine.throttle, dt)
        {
            state.puff_wait = exhaust.puff_gap_s;
            puff(exhaust, &pipe, exhaust.puff_quads, &mut out);
        }
    }
}

pub(super) fn said(
    defs: Res<Definitions>,
    switches: Res<Switches>,
    mut effects: ResMut<VehicleEffects>,
    (mut started, mut backfires): (MessageReader<EngineStarted>, MessageReader<Backfire>),
    vehicles: Query<(Seen, &EffectsState)>,
) {
    let pipe = |vehicle: Entity| {
        let ((_, of, placed, moving, gear, ..), state) = vehicles.get(vehicle).ok()?;
        let (def, block) = block(&defs, of)?;
        state.within.then(|| {
            (
                &block.exhaust,
                pipe_of(def, &block.exhaust, placed, velocity(placed, moving, gear)),
            )
        })
    };
    let mut flashes = Vec::new();
    {
        let mut out = effects.emit(&switches);
        for said in started.read() {
            if let Some((exhaust, pipe)) = pipe(said.vehicle) {
                puff(exhaust, &pipe, exhaust.puff_quads, &mut out);
            }
        }
        for said in backfires.read() {
            if let Some((exhaust, pipe)) = pipe(said.vehicle) {
                flashes.extend(backfire(exhaust, &pipe, &mut out));
            }
        }
    }
    effects.flashes.extend(flashes);
}
