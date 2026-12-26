/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Steam, leaks and pouring (handoff V10, step 2). Steam comes from the
//! grille and the hood's edges by `WearState.steam`, more of it through
//! an open hood. A leak drips from under the engine or the tank, and
//! where a parked vehicle drips the ground keeps a dark stain: a few a
//! vehicle, the oldest used again. A can being poured is a thin stream
//! down to the filler.

use bevy::prelude::*;

use super::{
    EffectsState, Emit, Forced, Form, GRAVITY, Kind, Scene, Seen, Stain, Switches, Tuning,
    VehicleEffects, block, due, quad, sheet::mark, velocity,
};
use crate::{
    effects::{
        pool::{Facing, Frames, Particle},
        rgb,
    },
    vehicle::{
        definition::{
            Definitions, VehicleDef,
            effects::{Drip, LeaksDef, Look, PourDef, SteamDef, xyz},
            parts::Reservoir,
        },
        parts::{PourStarted, PourStopped, work::Job},
        wear::SteamStarted,
    },
};

/// Steam for `dt` seconds at `strength` (0 to 1), with the hood `hood`
/// open (0 to 1).
#[allow(clippy::too_many_arguments)]
pub fn steam(
    def: &SteamDef,
    (strength, hood): (f32, f32),
    placed: &GlobalTransform,
    carried: Vec3,
    scale: f32,
    carry: &mut f32,
    dt: f32,
    out: &mut Emit,
) {
    let strength = strength.clamp(0.0, 1.0);
    out.strength(Kind::Steam, strength);
    if strength <= 0.0 {
        return;
    }
    let hood = hood.clamp(0.0, 1.0);
    let rate = def.rate * strength * (1.0 + hood * (def.open_more - 1.0)) * scale;
    for _ in 0..due(carry, rate, dt) {
        vent(def, hood, strength, placed, carried, out);
    }
}

fn vent(
    def: &SteamDef,
    hood: f32,
    strength: f32,
    placed: &GlobalTransform,
    carried: Vec3,
    out: &mut Emit,
) {
    let affine = placed.affine();
    // Through an open hood most of it rises from the engine.
    let from = if out.dice.roll() < hood * 0.8 {
        xyz(def.open)
    } else {
        xyz(def.vents[usize::from(out.dice.pick(def.vents.len().min(255) as u8))])
    };
    let mut particle = quad(
        &def.look,
        Form::Smoke,
        affine.transform_point3(from),
        affine.transform_vector3(Vec3::Y),
        carried,
        out.dice,
    );
    particle.alpha *= 0.5 + 0.5 * strength;
    out.dust(Kind::Steam, particle);
}

/// The burst as the radiator boils over.
pub fn burst(def: &SteamDef, hood: f32, placed: &GlobalTransform, carried: Vec3, out: &mut Emit) {
    out.strength(Kind::Steam, 1.0);
    for _ in 0..def.burst_quads {
        vent(def, hood, 1.0, placed, carried, out);
    }
}

/// The ground under a vehicle, where it stands on something that says
/// what it is: its height and its normal.
pub fn ground(gear: &crate::vehicle::dynamics::RunningGear) -> Option<(f32, Vec3)> {
    let down: Vec<_> = gear
        .wheels
        .iter()
        .filter(|wheel| wheel.fitted && wheel.grounded)
        .collect();
    if down.len() < 3 || down.iter().any(|wheel| wheel.surface.is_none()) {
        return None;
    }
    let count = down.len() as f32;
    let height = down.iter().map(|wheel| wheel.point.y).sum::<f32>() / count;
    let normal = down.iter().map(|wheel| wheel.normal).sum::<Vec3>() / count;
    Some((height, normal.normalize_or(Vec3::Y)))
}

/// One drop falls from `from`, in the world.
pub fn drop_from(look: &Look, drip: &Drip, size: f32, from: Vec3, carried: Vec3, out: &mut Emit) {
    let look = Look {
        colour: drip.colour,
        size_m: (size, size),
        ..*look
    };
    let particle = quad(&look, Form::Drop, from, Vec3::NEG_Y, carried, out.dice);
    out.dust(Kind::Drip, particle);
}

/// A drop has landed at `at`: the stain there grows, or a new one is
/// begun, in the place of the vehicle's oldest when it has as many as
/// it keeps (and of the oldest of all when there are as many as there
/// may be).
#[allow(clippy::too_many_arguments)]
pub fn stain(
    leaks: &LeaksDef,
    drip: &Drip,
    owner: Entity,
    (at, normal): (Vec3, Vec3),
    now: f32,
    most: usize,
    stains: &mut Vec<Stain>,
    out: &mut Emit,
) -> bool {
    if !out.on.on(Kind::Stain) || most == 0 || leaks.stains == 0 {
        return false;
    }
    out.asked.quads[Kind::Stain.index()] += 1;
    let colour = rgb(drip.colour);
    if let Some(stain) = stains.iter_mut().find(|stain| {
        stain.owner == owner
            && stain.colour == colour
            && stain.at.distance(at) < leaks.stain_apart_m
    }) {
        stain.size = (stain.size + leaks.stain_grow_m).min(leaks.stain_m.1);
        stain.at_s = now;
        return true;
    }
    let made = Stain {
        owner,
        at,
        normal,
        roll: out.dice.roll() * std::f32::consts::TAU,
        size: leaks.stain_m.0,
        colour,
        alpha: leaks.stain_alpha,
        cell: mark::STAIN.first + out.dice.pick(mark::STAIN.count),
        at_s: now,
    };
    let oldest = |stains: &[Stain], of: Option<Entity>| {
        stains
            .iter()
            .enumerate()
            .filter(|(_, stain)| of.is_none_or(|owner| stain.owner == owner))
            .min_by(|a, b| a.1.at_s.total_cmp(&b.1.at_s))
            .map(|(index, _)| index)
    };
    let own = stains.iter().filter(|stain| stain.owner == owner).count();
    if own >= leaks.stains {
        if let Some(index) = oldest(stains, Some(owner)) {
            stains[index] = made;
        }
    } else if stains.len() >= most {
        if let Some(index) = oldest(stains, None) {
            stains[index] = made;
        }
    } else {
        stains.push(made);
    }
    true
}

/// The stream of a can being poured into `filler` (in the world), for
/// `dt` seconds.
pub fn pour(
    def: &PourDef,
    reservoir: Reservoir,
    filler: Vec3,
    carried: Vec3,
    carry: &mut f32,
    dt: f32,
    out: &mut Emit,
) {
    out.strength(Kind::Pour, 1.0);
    let colour = match reservoir {
        Reservoir::Fuel(_) => def.fuel_colour,
        Reservoir::Coolant => def.water_colour,
        Reservoir::Oil => def.oil_colour,
    };
    // As long as the fall from the spout takes.
    let life = (2.0 * def.above_m / GRAVITY).sqrt();
    for _ in 0..due(carry, def.rate, dt) {
        let aside = Vec3::new(out.dice.roll() - 0.5, 0.0, out.dice.roll() - 0.5) * def.width_m;
        let particle = Particle {
            at: filler + Vec3::Y * def.above_m + aside,
            velocity: carried,
            life,
            size: (def.width_m, def.width_m),
            long: 5.0,
            facing: Facing::Flying,
            colour: rgb(colour),
            alpha: def.alpha,
            fade: 0.2,
            frames: Frames {
                first: super::sheet::dust::DROP.first
                    + out.dice.pick(super::sheet::dust::DROP.count),
                frames: 1,
            },
            gravity: GRAVITY,
            ..default()
        };
        out.dust(Kind::Pour, particle);
    }
}

/// Where a reservoir is filled, in the vehicle's frame.
pub fn filler(def: &VehicleDef, reservoir: Reservoir) -> Option<Vec3> {
    let fluids = &def.fittings.as_ref()?.fluids;
    Some(Vec3::from(match reservoir {
        Reservoir::Fuel(tank) => fluids.tanks_at[tank.min(1)],
        Reservoir::Coolant => fluids.coolant_at,
        Reservoir::Oil => fluids.oil_at,
    }))
}

pub(super) fn run(
    time: Res<Time>,
    defs: Res<Definitions>,
    (scene, switches, forced, tuning): (Res<Scene>, Res<Switches>, Res<Forced>, Res<Tuning>),
    mut effects: ResMut<VehicleEffects>,
    mut vehicles: Query<(Seen, &mut EffectsState)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let now = time.elapsed_secs();
    let most = effects.limits().stains;
    let mut stains = std::mem::take(&mut effects.stains);
    let before = stains.clone();
    {
        let mut out = effects.emit(&switches);
        for (seen, mut state) in &mut vehicles {
            let (owner, vehicle, placed, moving, gear, _, wear, _, panels, _, parts) = seen;
            let Some((def, block)) = block(&defs, vehicle) else {
                continue;
            };
            if !state.within {
                continue;
            }
            let state = &mut *state;
            let carried = velocity(placed, moving, gear);
            let affine = placed.affine();

            let strength = forced
                .steam
                .unwrap_or_else(|| wear.map_or(0.0, |wear| wear.steam));
            let hood = def
                .panel(&block.steam.hood)
                .zip(panels)
                .map_or(0.0, |(panel, panels)| panels.fraction(panel));
            steam(
                &block.steam,
                (strength, hood),
                placed,
                carried,
                scene.scale,
                &mut state.carry[Kind::Steam.index()],
                dt,
                &mut out,
            );

            let leaks = &block.leaks;
            let tank = parts
                .and_then(|parts| parts.wear.fuel_leak.iter().position(|leaks| *leaks))
                .unwrap_or(0)
                .min(leaks.fuel.len() - 1);
            let leaking = [
                (
                    forced.leaks[0] || wear.is_some_and(|wear| wear.coolant_leak),
                    &leaks.coolant,
                ),
                (
                    forced.leaks[1] || wear.is_some_and(|wear| wear.oil_leak),
                    &leaks.oil,
                ),
                (
                    forced.leaks[2] || wear.is_some_and(|wear| wear.fuel_leak),
                    &leaks.fuel[tank],
                ),
            ];
            let parked = carried.length() <= leaks.parked_ms;
            let under = ground(gear);
            for (index, (leaks_now, drip)) in leaking.into_iter().enumerate() {
                if !leaks_now {
                    continue;
                }
                out.strength(Kind::Drip, 1.0);
                let drops = due(&mut state.drips[index], drip.rate, dt);
                let from = affine.transform_point3(xyz(drip.at));
                for _ in 0..drops {
                    drop_from(&tuning.drip, drip, leaks.drop_m, from, carried, &mut out);
                    if let (true, Some((height, normal))) = (parked, under) {
                        let at = Vec3::new(from.x, height, from.z);
                        stain(
                            leaks,
                            drip,
                            owner,
                            (at, normal),
                            now,
                            most,
                            &mut stains,
                            &mut out,
                        );
                    }
                }
            }

            if let Some(reservoir) = state.pouring
                && let Some(at) = filler(def, reservoir)
            {
                pour(
                    &block.pour,
                    reservoir,
                    affine.transform_point3(at),
                    carried,
                    &mut state.carry[Kind::Pour.index()],
                    dt,
                    &mut out,
                );
            }
        }
    }
    if stains != before {
        effects.marks_changed = true;
    }
    effects.stains = stains;
}

pub(super) fn said(
    defs: Res<Definitions>,
    switches: Res<Switches>,
    mut effects: ResMut<VehicleEffects>,
    (mut boiled, mut pouring, mut poured): (
        MessageReader<SteamStarted>,
        MessageReader<PourStarted>,
        MessageReader<PourStopped>,
    ),
    mut vehicles: Query<(Seen, &mut EffectsState)>,
) {
    let mut out = effects.emit(&switches);
    for said in boiled.read() {
        let Ok(((_, vehicle, placed, moving, gear, .., panels, _, _), state)) =
            vehicles.get(said.vehicle)
        else {
            continue;
        };
        let Some((def, block)) = block(&defs, vehicle) else {
            continue;
        };
        if !state.within {
            continue;
        }
        let hood = def
            .panel(&block.steam.hood)
            .zip(panels)
            .map_or(0.0, |(panel, panels)| panels.fraction(panel));
        burst(
            &block.steam,
            hood,
            placed,
            velocity(placed, moving, gear),
            &mut out,
        );
    }
    for said in pouring.read() {
        if let (Ok((_, mut state)), Job::Pour(reservoir)) =
            (vehicles.get_mut(said.vehicle), said.job)
        {
            state.pouring = Some(reservoir);
        }
    }
    for said in poured.read() {
        if let Ok((_, mut state)) = vehicles.get_mut(said.vehicle) {
            state.pouring = None;
        }
    }
}
