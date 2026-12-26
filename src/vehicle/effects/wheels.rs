/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the wheels throw (handoff V10, step 3): by the ground a tyre is
//! on and how wet it is, from its road speed, its slide and its load.
//! What each ground throws is a table in `vehicle_effects.ron`: a dry
//! and a wet list, each entry a rate for a wheel that rolls and one for
//! a tread that slides. What a rolling wheel lifts is let go behind it;
//! what a sliding tread throws goes the way the tread moves over the
//! ground, so a spinning wheel throws back and a locked one ploughs
//! ahead. Besides: a bow wave and a splash in water, dust from under
//! the body on a hard landing, sparks from a flat tyre or a bare drum
//! on tarmac, a puff from a burst and from a blow, glass from a broken
//! lamp, and skid marks on tarmac.

use bevy::prelude::*;

use super::{
    EffectsState, Emit, Forced, Form, GRAVITY, Kind, Scene, Seen, SkidPiece, Switches, Throw,
    Tuning, VehicleEffects, block, due, quad, smooth, velocity,
};
use crate::{
    effects::{
        pool::{Dice, Facing, Frames, Particle},
        rgb,
        sheet::glow,
    },
    vehicle::{
        definition::{
            Definitions, VehicleDef,
            effects::{EffectsDef, LampKind, Look, WheelsDef, xyz},
        },
        wear::{ImpactTaken, LampBroken, TyrePunctured, Zone},
    },
    world::{
        terrain::{
            Surface,
            ground::{PuddleMap, SurfaceWater},
        },
        water::Water,
    },
};

/// What the effects keep of one wheel from frame to frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WheelKept {
    pub carry: [f32; Kind::COUNT],
    pub load_was: f32,
    pub in_water: bool,
    /// Where the skid mark it is leaving has got to: its two edges and
    /// its middle.
    pub skid: Option<(Vec3, Vec3, Vec3)>,
}

/// A wheel, as its effects read it. Everything is in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    /// On the ground.
    pub down: bool,
    /// It has a tyre, and the tyre is flat.
    pub fitted: bool,
    pub flat: bool,
    /// A front wheel; and the way out from the vehicle's middle.
    pub front: bool,
    pub out: Vec3,
    pub point: Vec3,
    pub normal: Vec3,
    /// The way it rolls.
    pub forward: Vec3,
    /// Road speed, m/s, forward positive.
    pub speed: f32,
    /// How the tread moves over the ground where it touches, m/s.
    pub tread: Vec3,
    /// Its load over its load at rest.
    pub load: f32,
    /// The share of what the ground's table says a rolling wheel lifts
    /// that this one does: less in the track of a wheel ahead of it
    /// (`WheelsDef::follow`).
    pub lifts: f32,
    pub surface: Option<Surface>,
    pub wetness: f32,
    /// Its slip over the slip its tyre grips most at.
    pub slip: f32,
    /// Metres of water over the ground it is on.
    pub depth: f32,
    pub radius: f32,
    pub width: f32,
}

impl Default for Wheel {
    fn default() -> Self {
        Self {
            down: true,
            fitted: true,
            flat: false,
            front: true,
            out: Vec3::X,
            point: Vec3::ZERO,
            normal: Vec3::Y,
            forward: Vec3::NEG_Z,
            speed: 0.0,
            tread: Vec3::ZERO,
            load: 1.0,
            lifts: 1.0,
            surface: Some(Surface::Tarmac),
            wetness: 0.0,
            slip: 0.0,
            depth: 0.0,
            radius: 0.39,
            width: 0.2,
        }
    }
}

impl Wheel {
    /// The way the vehicle is going there.
    fn travel(&self) -> Vec3 {
        if self.speed < 0.0 {
            -self.forward
        } else {
            self.forward
        }
    }
}

/// The rate of one entry of a ground's table for a wheel: quads a
/// second, and the share of them the sliding tread throws.
pub fn rate(throw: &Throw, wheel: &Wheel, throws: f32) -> (f32, f32) {
    let rolling = throw.rolling * (wheel.speed.abs() - throw.from_kmh / 3.6).max(0.0) * wheel.lifts;
    let sliding = throw.sliding * (wheel.tread.length() - throw.slide_from_ms).max(0.0);
    let load = wheel.load.clamp(0.0, 1.5).sqrt();
    let all = ((rolling + sliding) * throws * load).min(throw.most);
    (
        all,
        if all > 0.0 {
            sliding / (rolling + sliding)
        } else {
            0.0
        },
    )
}

fn spark(look: &Look, at: Vec3, way: Vec3, carried: Vec3, dice: &mut Dice) -> Particle {
    Particle {
        at,
        velocity: carried
            + dice.cone(way.normalize_or(Vec3::Y), look.spread_deg.to_radians())
                * dice.between(look.speed_ms),
        life: dice.between(look.life_s),
        size: look.size_m,
        long: 8.0,
        facing: Facing::Flying,
        colour: rgb(look.colour) * dice.about(0.3),
        alpha: look.alpha,
        frames: Frames {
            first: glow::SPARK.first + dice.pick(glow::SPARK.count),
            frames: 1,
        },
        drag: look.drag,
        gravity: GRAVITY * look.gravity,
        ..default()
    }
}

/// What one wheel throws in `dt` seconds. `carried` is how the vehicle
/// moves; `scale` how much of the data's rates there is room for.
#[allow(clippy::too_many_arguments)]
pub fn throws(
    tuning: &Tuning,
    def: &WheelsDef,
    wheel: &Wheel,
    carried: Vec3,
    scale: f32,
    kept: &mut WheelKept,
    dt: f32,
    out: &mut Emit,
) {
    let load_was = std::mem::replace(&mut kept.load_was, wheel.load);
    let (Some(surface), true) = (wheel.surface, wheel.down) else {
        kept.in_water = false;
        return;
    };
    let roll = wheel.speed.abs();
    let travel = wheel.travel();
    let across = wheel.forward.cross(wheel.normal).normalize_or(Vec3::X);
    let water = &tuning.water;
    let in_water = surface == Surface::Water || wheel.depth >= water.from_m;
    let was_in_water = std::mem::replace(&mut kept.in_water, in_water);
    if in_water {
        let deep = smooth(water.from_m, water.full_m, wheel.depth).max(0.25);
        let surface_at = wheel.point + Vec3::Y * wheel.depth.max(0.0);
        if wheel.front {
            let wave = (water.wave * roll * deep).min(water.wave_most) * scale;
            out.strength(Kind::Wave, wave / water.wave_most.max(1e-3));
            for _ in 0..due(&mut kept.carry[Kind::Wave.index()], wave, dt) {
                let way = travel + wheel.out * 0.6 + Vec3::Y * 0.8;
                let particle = quad(
                    &water.wave_look,
                    Form::Puff,
                    surface_at + travel * wheel.radius * 0.6,
                    way,
                    carried * 0.6,
                    out.dice,
                );
                out.dust(Kind::Wave, particle);
            }
        }
        if !was_in_water && roll >= water.splash_from_ms {
            let quads = ((water.splash * roll * deep) as u32).min(water.splash_most);
            out.strength(Kind::Splash, 1.0);
            for _ in 0..quads {
                let round = out.dice.roll() * std::f32::consts::TAU;
                let way = Vec3::Y + (travel * round.cos() + across * round.sin()) * 0.7;
                let particle = quad(
                    &water.splash_look,
                    Form::Drop,
                    surface_at,
                    way,
                    carried * 0.5,
                    out.dice,
                );
                out.dust(Kind::Splash, particle);
            }
        }
        kept.skid = None;
        return;
    }

    let ground = tuning.grounds.of(surface);
    let wet = tuning.wet_share(wheel.wetness);
    for (list, share) in [(&ground.dry, 1.0 - wet), (&ground.wet, wet)] {
        if share <= 0.0 {
            continue;
        }
        for throw in list {
            let (all, sliding) = rate(throw, wheel, def.throw);
            let all = all * share * scale;
            out.strength(throw.what, all / throw.most.max(1e-3));
            for _ in 0..due(&mut kept.carry[throw.what.index()], all, dt) {
                let aside = across * (out.dice.roll() - 0.5) * wheel.width;
                let particle = if out.dice.roll() < sliding {
                    // The way the tread moves over the ground.
                    let way = wheel.tread.normalize_or(-travel) + wheel.normal * throw.up;
                    quad(
                        &throw.look,
                        throw.form,
                        wheel.point + wheel.normal * 0.05 + aside,
                        way,
                        wheel.tread * 0.5,
                        out.dice,
                    )
                } else {
                    // Let go behind the wheel, with a share of the
                    // vehicle's speed.
                    let way = -travel * 0.5 + wheel.normal * throw.up;
                    quad(
                        &throw.look,
                        throw.form,
                        wheel.point - travel * wheel.radius * def.behind
                            + wheel.normal * 0.1
                            + aside,
                        way,
                        carried * throw.carried,
                        out.dice,
                    )
                };
                out.dust(throw.what, particle);
            }
        }
    }

    // A hard landing, or a bump stop: dust from under the body.
    if wheel.load >= def.landing_load && load_was < def.landing_load {
        let quads = (def.landing_quads as f32 * ground.dust * (1.0 - wet)).round() as u32;
        if quads > 0 {
            out.strength(Kind::Landing, 1.0);
        }
        let look = Look {
            colour: ground.dust_colour,
            ..tuning.landing
        };
        for _ in 0..quads {
            let round = out.dice.roll() * std::f32::consts::TAU;
            let way = wheel.normal * 0.4 + travel * round.cos() + across * round.sin();
            let particle = quad(
                &look,
                Form::Puff,
                wheel.point - wheel.out * 0.4 + wheel.normal * 0.15,
                way,
                carried * 0.3,
                out.dice,
            );
            out.dust(Kind::Landing, particle);
        }
    }

    // A flat tyre or a bare drum on tarmac: sparks.
    let sparks = match (surface.sealed(), wheel.fitted, wheel.flat) {
        (true, false, _) => def.drum_sparks,
        (true, true, true) => def.flat_sparks,
        _ => 0.0,
    };
    let sparks = (sparks * roll * scale).min(60.0);
    if sparks > 0.0 {
        out.strength(Kind::Sparks, sparks / 60.0);
    }
    for _ in 0..due(&mut kept.carry[Kind::Sparks.index()], sparks, dt) {
        let way = -travel + wheel.normal * 0.35;
        let particle = spark(
            &tuning.sparks,
            wheel.point + wheel.normal * 0.02,
            way,
            carried * 0.5,
            out.dice,
        );
        out.glow(Kind::Sparks, particle);
    }

    kept.skid = skid(def, wheel, surface, across, kept.skid, out);
}

/// Carries a wheel's skid mark on: gives where it has got to, and lays
/// a piece (into `laid`) when the wheel has gone far enough.
fn skid(
    def: &WheelsDef,
    wheel: &Wheel,
    surface: Surface,
    across: Vec3,
    last: Option<(Vec3, Vec3, Vec3)>,
    out: &mut Emit,
) -> Option<(Vec3, Vec3, Vec3)> {
    let sliding = surface.sealed()
        && wheel.fitted
        && wheel.slip >= def.skid_slip
        && wheel.tread.length() >= def.skid_slide_ms
        && out.on.on(Kind::Skid);
    if !sliding {
        return None;
    }
    out.strength(
        Kind::Skid,
        (wheel.slip / def.skid_slip - 1.0).clamp(0.2, 1.0),
    );
    let half = across * wheel.width * 0.5;
    let here = (wheel.point - half, wheel.point + half, wheel.point);
    let Some(last) = last else {
        return Some(here);
    };
    if here.2.distance(last.2) < def.skid_step_m {
        return Some(last);
    }
    out.asked.quads[Kind::Skid.index()] += 1;
    Some(here)
}

/// The piece of skid mark between where a wheel's mark was and is.
pub fn piece(
    def: &WheelsDef,
    was: (Vec3, Vec3, Vec3),
    now: (Vec3, Vec3, Vec3),
    normal: Vec3,
    slip: f32,
    at_s: f32,
) -> SkidPiece {
    SkidPiece {
        corners: [was.0, now.0, now.1, was.1],
        normal,
        at_s,
        alpha: def.skid_alpha * (slip / def.skid_slip - 0.6).clamp(0.4, 1.0),
        fade_s: def.skid_fade_s,
    }
}

/// The puff of a tyre that bursts.
pub fn burst(tuning: &Tuning, def: &WheelsDef, at: Vec3, carried: Vec3, out: &mut Emit) {
    out.strength(Kind::Burst, 1.0);
    for _ in 0..def.burst_quads {
        let particle = quad(
            &tuning.burst,
            Form::Puff,
            at,
            Vec3::Y,
            carried * 0.5,
            out.dice,
        );
        out.dust(Kind::Burst, particle);
    }
}

/// A blow of `kmh` at `at`, from the way `from` (out of the body).
pub fn impact(
    tuning: &Tuning,
    def: &WheelsDef,
    (at, from): (Vec3, Vec3),
    kmh: f32,
    carried: Vec3,
    out: &mut Emit,
) {
    let quads = ((def.impact_quads * kmh).round() as u32).clamp(1, def.impact_most.max(1));
    out.strength(Kind::Impact, quads as f32 / def.impact_most.max(1) as f32);
    for _ in 0..quads {
        let particle = quad(
            &tuning.impact,
            Form::Puff,
            at,
            from + Vec3::Y * 0.5,
            carried * 0.3,
            out.dice,
        );
        out.dust(Kind::Impact, particle);
    }
    if kmh >= def.sparks_kmh {
        for _ in 0..quads {
            let particle = spark(
                &tuning.sparks,
                at,
                from + Vec3::Y * 0.3,
                carried * 0.5,
                out.dice,
            );
            out.glow(Kind::Impact, particle);
        }
    }
}

/// The glass of a lamp that breaks.
pub fn shards(
    tuning: &Tuning,
    def: &WheelsDef,
    (at, from): (Vec3, Vec3),
    carried: Vec3,
    out: &mut Emit,
) {
    out.strength(Kind::Glass, 1.0);
    for _ in 0..def.lamp_shards {
        let particle = quad(&tuning.shards, Form::Shard, at, from, carried, out.dice);
        out.dust(Kind::Glass, particle);
    }
}

/// Where a blow to a zone is shown, and the way out of the body there,
/// in the vehicle's frame.
pub fn zone_at(
    def: &WheelsDef,
    zone: Zone,
    wheel_at: impl Fn(usize) -> Option<Vec3>,
) -> (Vec3, Vec3) {
    let (middle, half) = (xyz(def.body_at), xyz(def.body_half));
    let side = |way: Vec3| (middle + way * half, way);
    match zone {
        Zone::Front => side(Vec3::NEG_Z),
        Zone::Rear => side(Vec3::Z),
        Zone::Left => side(Vec3::NEG_X),
        Zone::Right => side(Vec3::X),
        Zone::Under => side(Vec3::NEG_Y),
        Zone::Top => side(Vec3::Y),
        Zone::Wheel(wheel) => wheel_at(wheel).map_or_else(
            || side(Vec3::NEG_Y),
            |at| {
                (
                    at,
                    Vec3::new(at.x - middle.x, 0.0, 0.0).normalize_or(Vec3::Y),
                )
            },
        ),
    }
}

/// The ground and the water a wheel may be in.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Wetlands<'w> {
    river: Option<Res<'w, Water>>,
    puddles: Option<Res<'w, PuddleMap>>,
    water: Option<Res<'w, SurfaceWater>>,
}

impl Wetlands<'_> {
    /// Metres of water over the ground at a wheel's contact.
    fn depth(&self, point: Vec3, from_m: f32) -> f32 {
        let river = self
            .river
            .as_ref()
            .and_then(|river| river.at(Vec2::new(point.x, point.z)))
            .map_or(0.0, |water| (water.surface - point.y).max(0.0));
        let puddle =
            self.puddles
                .as_ref()
                .zip(self.water.as_ref())
                .is_some_and(|(puddles, water)| {
                    water.puddles > 0.0 && puddles.bed_at(point.x, point.z) < water.puddles
                });
        // A puddle is as deep as it takes to splash, and no deeper.
        river.max(if puddle { from_m } else { 0.0 })
    }
}

/// The wheels of a vehicle as their effects read them.
pub fn wheels_of(
    def: &VehicleDef,
    placed: &GlobalTransform,
    gear: &crate::vehicle::dynamics::RunningGear,
    flat: impl Fn(usize) -> bool,
    depth: impl Fn(Vec3) -> f32,
    forced: Option<(Surface, f32)>,
) -> Vec<Wheel> {
    let count = gear.wheels.len().max(1);
    let rest = def.mass_kg * GRAVITY / count as f32;
    let (up, nose, right) = (*placed.up(), *placed.forward(), *placed.right());
    let middle = def.centre_of_mass();
    let follow = def
        .effects
        .as_ref()
        .map_or(1.0, |block| block.wheels.follow);
    let centres = &def.rig.wheel_centres;
    // A wheel follows one that is ahead of it within a tyre's width of
    // its own track.
    let follows = |index: usize| {
        centres.get(index).is_some_and(|own| {
            centres.iter().any(|other| {
                other.z < own.z - def.wheels.radius && (other.x - own.x).abs() < def.wheels.width
            })
        })
    };
    gear.wheels
        .iter()
        .enumerate()
        .map(|(index, wheel)| {
            let centre = def.rig.wheel_centres.get(index).copied().unwrap_or(middle);
            let forward = Quat::from_axis_angle(up, wheel.steer) * nose;
            let across = forward.cross(wheel.normal).normalize_or(right);
            let surface = forced.map(|(surface, _)| surface).or(wheel.surface);
            let slip = def.chassis.as_ref().map_or(0.0, |chassis| {
                let ground = chassis.tyres.grip(surface.unwrap_or_default());
                let grip = chassis
                    .axles
                    .iter()
                    .find(|axle| axle.left == index || axle.right == index)
                    .map_or(*ground, |axle| axle.grip(ground));
                let peak = |curve: &crate::vehicle::definition::chassis::Curve| {
                    (curve.peak / curve.stiffness.max(1e-6)).max(1e-4)
                };
                (wheel.slip_ratio.abs() / peak(&grip.long))
                    .max(wheel.slip_angle.abs() / peak(&grip.lat))
            });
            Wheel {
                down: wheel.grounded,
                fitted: wheel.fitted,
                flat: flat(index),
                front: centre.z < middle.z,
                out: if centre.x < middle.x { -right } else { right },
                point: wheel.point,
                normal: wheel.normal,
                forward,
                speed: gear.speed,
                tread: forward * (gear.speed - wheel.spin * def.wheels.radius)
                    + across * gear.speed * wheel.slip_angle.sin(),
                load: wheel.load / rest.max(1.0),
                lifts: if follows(index) { follow } else { 1.0 },
                surface,
                wetness: forced.map_or(wheel.wetness, |(_, wetness)| wetness),
                slip,
                depth: depth(wheel.point),
                radius: def.wheels.radius,
                width: def.wheels.width,
            }
        })
        .collect()
}

pub(super) fn run(
    time: Res<Time>,
    defs: Res<Definitions>,
    (scene, switches, forced, tuning): (Res<Scene>, Res<Switches>, Res<Forced>, Res<Tuning>),
    wetlands: Wetlands,
    mut effects: ResMut<VehicleEffects>,
    mut vehicles: Query<(Seen, &mut EffectsState)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let now = time.elapsed_secs();
    let mut laid = Vec::new();
    {
        let mut out = effects.emit(&switches);
        for (seen, mut state) in &mut vehicles {
            let (_, vehicle, placed, moving, gear, .., parts_state, _) = seen;
            let Some((def, block)) = block(&defs, vehicle) else {
                continue;
            };
            state.wheels.resize(gear.wheels.len(), default());
            if !state.within {
                continue;
            }
            let carried = velocity(placed, moving, gear);
            let wheels = wheels_of(
                def,
                placed,
                gear,
                |wheel| {
                    parts_state
                        .and_then(|parts| parts.tyres.get(wheel))
                        .is_some_and(|tyre| tyre.drop > 0.0)
                },
                |point| wetlands.depth(point, tuning.water.from_m),
                forced.ground,
            );
            for (wheel, kept) in wheels.iter().zip(&mut state.wheels) {
                let was = kept.skid;
                throws(
                    &tuning,
                    &block.wheels,
                    wheel,
                    carried,
                    scene.scale,
                    kept,
                    dt,
                    &mut out,
                );
                if let (Some(was), Some(is)) = (was, kept.skid)
                    && was != is
                {
                    laid.push(piece(&block.wheels, was, is, wheel.normal, wheel.slip, now));
                }
            }
        }
    }
    for piece in laid {
        effects.skid(piece);
    }
}

pub(super) fn said(
    defs: Res<Definitions>,
    (switches, tuning): (Res<Switches>, Res<Tuning>),
    mut effects: ResMut<VehicleEffects>,
    (mut punctures, mut blows, mut lamps): (
        MessageReader<TyrePunctured>,
        MessageReader<ImpactTaken>,
        MessageReader<LampBroken>,
    ),
    vehicles: Query<(Seen, &EffectsState)>,
) {
    let mut out = effects.emit(&switches);
    let seen = |vehicle: Entity| {
        let ((_, of, placed, moving, gear, ..), state) = vehicles.get(vehicle).ok()?;
        let (def, block) = block(&defs, of)?;
        state
            .within
            .then(|| (def, block, placed, gear, velocity(placed, moving, gear)))
    };
    for said in punctures.read() {
        if said.slow {
            continue;
        }
        if let Some((_, block, _, gear, carried)) = seen(said.vehicle)
            && let Some(wheel) = gear.wheels.get(said.wheel)
        {
            burst(&tuning, &block.wheels, wheel.centre, carried, &mut out);
        }
    }
    for said in blows.read() {
        if let Some((def, block, placed, _, carried)) = seen(said.vehicle) {
            let (at, from) = zone_at(&block.wheels, said.zone, |wheel| {
                def.rig.wheel_centres.get(wheel).copied()
            });
            let affine = placed.affine();
            impact(
                &tuning,
                &block.wheels,
                (
                    affine.transform_point3(at),
                    affine.transform_vector3(from).normalize_or(Vec3::Y),
                ),
                said.strength,
                carried,
                &mut out,
            );
        }
    }
    for said in lamps.read() {
        if let Some((def, block, placed, _, carried)) = seen(said.vehicle)
            && let Some(lamp) = block
                .lamps
                .iter()
                .find(|lamp| lamp.kind == LampKind::Head(said.lamp))
        {
            let affine = placed.affine();
            shards(
                &tuning,
                &block.wheels,
                (
                    affine.transform_point3(EffectsDef::point(def, &lamp.at)),
                    affine
                        .transform_vector3(xyz(lamp.facing))
                        .normalize_or(Vec3::Y),
                ),
                carried,
                &mut out,
            );
        }
    }
}
