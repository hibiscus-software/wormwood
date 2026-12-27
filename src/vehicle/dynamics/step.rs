/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The vehicle's physics step. For each vehicle that is awake:
//!
//! 1. The steering follows the controls.
//! 2. Each wheel's cylinder is cast down from the top of its travel; the
//!    hit gives the travel, the contact and the ground under it.
//! 3. Each axle's springs make the loads on its two wheels.
//! 4. The powertrain reads the key, the levers and the pedals, and the
//!    driveline is stepped as one (`powertrain::line`): the engine, the
//!    clutch, the gears and every wheel with its tyre and brake.
//! 5. Below walking pace a tyre holds the ground instead of slipping.
//! 6. Load and tyre forces are put on the body at the contact, with the
//!    air's drag at the centre of mass.
//!
//! The forces never wake a body: a parked vehicle sleeps, and it is the
//! controls that wake it (`super::wake_on_controls`). An engine that
//! turns keeps its vehicle awake.

use std::time::Instant;

use avian3d::prelude::*;
use bevy::{ecs::system::SystemParam, prelude::*};

use crate::{
    physics::{GRAVITY, GameLayer},
    world::{
        terrain::{
            Surface, SurfaceTag, TerrainCollider,
            ground::{GroundMap, SurfaceWater},
            surface,
        },
        water::Water,
    },
};

use super::{
    super::{
        Vehicle,
        definition::{
            Definitions, VehicleDef,
            chassis::{Chassis, Grip},
        },
        parts::PartsState,
        powertrain::{
            AutoClutch, Drivetrain, Told, engine,
            line::{self, Wheel},
        },
    },
    RunningGear, StepCost, VehicleControls, steering,
    suspension::{AxleTravel, Spring, axle_loads, beam_loads},
    tyre::{self, Rolling},
    wheel_shares,
};

/// How far past the top of its travel a wheel is taken to have risen at
/// the most, metres: a tyre found deeper in the ground than this pushes
/// as one this deep does.
const HEADROOM: f32 = 0.15;
/// A cast that meets something nearer than this began inside it, metres.
const INSIDE: f32 = 1e-4;
/// A wheel that found nothing is looked for under the terrain from this
/// far above its cast, metres.
const OVERHEAD: f32 = 3.0;
/// Density of air, kg/m³.
const AIR: f32 = 1.225;
/// A hit whose normal leans further than this from the body's vertical is
/// a wall, not ground (the cosine).
const GROUND_LEAN: f32 = 0.2;
/// The suspension's speed is taken from the travel's change, and held to
/// this, m/s: a cast that jumps a ledge is not a shock to the damper.
const TRAVEL_SPEED: f32 = 8.0;
/// A wheel settles into soft ground over about this long, seconds.
const SINK_TIME: f32 = 0.15;
/// The hold at low speed: the share of the contact's speed it takes off in
/// a step, and the share of its drift from where it gripped that it
/// corrects in a step.
const HOLD_SPEED: f32 = 0.6;
const HOLD_DRIFT: f32 = 0.15;
/// The hold sideways pushes at the ground, under the centre of mass, so
/// it rolls the body as well as stopping it: the contact answers a push
/// as a mass smaller than the one on the wheel, by one and the mass
/// times that height squared over the inertia in roll (1.9 for the jeep
/// with its driver, 2.1 for the empty trucks, 2.7 and 3.1 for the trucks
/// with their full loads high on the bed). With the suspension's own
/// answer to the roll, past about 2.4 the two overshoot further each
/// step: a full truck shook where it stood, its tyres at their grip
/// from side to side sixty times a second, and never slept (handoff V8).
/// Up to this much the hold is as it was; beyond it, it is eased by the
/// square of the excess.
const HOLD_STEADY: f32 = 2.15;
/// An engine that turns keeps its body awake. Its shake is not modelled,
/// so a force too small to matter (newtons) says so to the physics.
const AWAKE: f32 = 1e-3;

/// What the ground is, for tyres.
#[derive(SystemParam)]
pub(super) struct Ground<'w, 's> {
    terrain: Query<'w, 's, (), With<TerrainCollider>>,
    tags: Query<'w, 's, &'static SurfaceTag>,
    map: Option<Res<'w, GroundMap>>,
    water: Option<Res<'w, SurfaceWater>>,
    /// The river and the brook.
    river: Option<Res<'w, Water>>,
}

impl Ground<'_, '_> {
    /// The surface of the collider `entity` at `point`, and how wet it is.
    /// The terrain answers from its ground map, anything else from its
    /// tag; something with neither is hard and dry-or-wet like tarmac.
    fn under(&self, entity: Entity, point: Vec3) -> (Option<Surface>, f32) {
        let surface = if let Ok(tag) = self.tags.get(entity) {
            Some(tag.0)
        } else if self.terrain.contains(entity) {
            self.map
                .as_ref()
                .map(|map| map.surface_at(point.x, point.z))
        } else {
            None
        };
        let wetness = self.water.as_ref().map_or(0.0, |water| {
            surface::wetness(surface.unwrap_or(Surface::Tarmac), water)
        });
        (surface, wetness)
    }
}

/// The travel of the bogie's axle ahead, kept until the one behind is
/// read.
type BeamTravel = AxleTravel;

/// Where a wheel's cast landed.
struct Landing {
    entity: Entity,
    /// Metres risen from rest.
    travel: f32,
    centre: Vec3,
    point: Vec3,
    normal: Vec3,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The torque (N m) the brake pedal holds each wheel with.
fn brakes(def: &VehicleDef, chassis: &Chassis, controls: &VehicleControls) -> Vec<f32> {
    let weight = def.mass_kg * GRAVITY;
    let pedal = controls.brake.clamp(0.0, 1.0) * chassis.brakes.peak_g * weight * def.wheels.radius;
    let mut brake = vec![0.0; def.wheels.nodes.len()];
    let rear_axles = (chassis.axles.len() - 1).max(1) as f32;
    for (at, axle) in chassis.axles.iter().enumerate() {
        let share = if at == 0 {
            chassis.brakes.front_bias
        } else {
            (1.0 - chassis.brakes.front_bias) / rear_axles
        };
        for wheel in [axle.left, axle.right] {
            brake[wheel] = 0.5 * pedal * share;
        }
    }
    brake
}

/// The jack is looked for this far below where it would stand at its
/// longest, metres, and pushes with no more than this many times the
/// corner's weight.
const JACK_REACH: f32 = 0.6;
const JACK_MOST: f32 = 3.0;

/// A wheel on the ground, before its tyre is stepped.
struct Tread<'a> {
    landing: &'a Landing,
    /// The ground's grip as this wheel's axle has it.
    grip: Grip,
    /// What the grip is scaled by: wetness, load, the drum.
    scale: f32,
    /// Brake and rolling resistance, N m.
    resist: f32,
    /// Of the tyre, or of the drum the corner stands on.
    radius: f32,
    /// The wheel's own forward and right, along the ground.
    ahead: Vec3,
    aside: Vec3,
    /// The contact's speed over the ground along them.
    forward: f32,
    sideways: f32,
    found: Option<Surface>,
    wetness: f32,
}

/// The vehicles the step works on.
type Stepped<'a> = (
    Entity,
    &'a Vehicle,
    &'a VehicleControls,
    &'a mut RunningGear,
    &'a mut Drivetrain,
    &'a PartsState,
    &'a AutoClutch,
    &'a ComputedCenterOfMass,
    &'a ComputedMass,
    &'a ComputedAngularInertia,
    Forces,
);

pub(super) fn step(
    time: Res<Time>,
    defs: Res<Definitions>,
    spatial: SpatialQuery,
    ground: Ground,
    mut cost: ResMut<StepCost>,
    mut told: Told,
    // Not one that sleeps, nor one held because its ground does not stand
    // (`world::terrain::tiles`).
    mut vehicles: Query<Stepped, (Without<Sleeping>, Without<RigidBodyDisabled>)>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let started = Instant::now();
    // The ground and props: never a vehicle's own hulls.
    let filter = SpatialQueryFilter::from_mask([GameLayer::Terrain, GameLayer::Dynamic]);
    let mut stepped = 0;
    for (
        entity,
        vehicle,
        controls,
        mut gear,
        mut drivetrain,
        supplies,
        auto,
        balance,
        body_mass,
        body_inertia,
        mut forces,
    ) in &mut vehicles
    {
        let def = defs.get(vehicle.def);
        let Some(chassis) = &def.chassis else {
            continue;
        };
        stepped += 1;
        let gear = &mut *gear;
        let drivetrain = &mut *drivetrain;
        if drivetrain.running || drivetrain.cranking || drivetrain.crank.speed != 0.0 {
            forces.apply_force(Vec3::Y * AWAKE);
        }
        let mut forces = forces.non_waking();
        let (at, turn) = (forces.position(), forces.rotation());
        let (right, up, forward) = (turn * Vec3::X, turn * Vec3::Y, turn * Vec3::NEG_Z);
        let Ok(down) = Dir3::new(-up) else {
            continue;
        };
        // On the jack it is held where it stands, whatever the driver
        // does.
        let on_jack = VehicleControls {
            throttle: 0.0,
            brake: 1.0,
            handbrake: true,
            ..*controls
        };
        let controls = if supplies.jacked.is_some() {
            &on_jack
        } else {
            controls
        };
        let velocity = forces.linear_velocity();
        let centres = &def.rig.wheel_centres;
        let suspension = &chassis.suspension;
        let (radius, drum) = (def.wheels.radius, chassis.tyres.drum_radius);

        // 1. Steering.
        let speed = velocity.dot(forward);
        gear.steer =
            steering::turn_towards(&chassis.steering, gear.steer, controls.steer, speed, dt);
        let wheelbase = chassis.wheelbase(centres);
        let front = &chassis.axles[0];
        let front_track = centres[front.right].x - centres[front.left].x;
        let curve = steering::curvature(&chassis.steering, gear.steer, wheelbase, front_track);
        for axle in &chassis.axles {
            for wheel in [axle.left, axle.right] {
                gear.wheels[wheel].steer = if axle.steered {
                    steering::wheel_angle(curve, wheelbase, centres[wheel].x)
                } else {
                    0.0
                };
            }
        }

        // 2. The casts.
        let shares = wheel_shares(def);
        let landings: Vec<Option<Landing>> = gear
            .wheels
            .iter()
            .enumerate()
            .map(|(at_wheel, wheel)| {
                let (shape, short) = if wheel.fitted {
                    (&gear.tyre, 0.0)
                } else {
                    (&gear.drum, radius - drum)
                };
                // A flat tyre lets its corner down as soft ground does.
                let flat = if wheel.fitted {
                    supplies.tyres.get(at_wheel).map_or(0.0, |tyre| tyre.drop)
                } else {
                    0.0
                };
                // The cast starts a wheel's radius above where the wheel
                // rests, so that a wheel must be buried past its top to
                // begin inside the ground (handoff VT1c: it began 0.23 m
                // up on the trucks, and a wheel pushed deeper than that
                // found nothing, carried nothing and stayed down).
                let most = suspension.travel_up + HEADROOM;
                let top = most.max(radius);
                let reach =
                    top + suspension.travel_down + short + wheel.sink.max(0.0) + flat + 0.01;
                let steered = turn * Quat::from_rotation_y(wheel.steer);
                let axis = steered * Vec3::X;
                let origin = at + turn * (centres[at_wheel] + Vec3::Y * top);
                // A wheel that is in the ground past its top is pushed by
                // the body's own up as one at the top of its spring's
                // travel is, short of the bump stop: about twice its
                // share of the weight on the jeep and three to four
                // times on the trucks, so that the body rises out. Past
                // the stop it was thrown (a jeep put down half a metre
                // deep went over onto its side); with a fifth of the
                // travel it stayed where it was.
                let deepest = suspension.travel_up - suspension.bump_stop_length;
                let buried = |entity: Entity| {
                    let risen = deepest;
                    let centre = at + turn * (centres[at_wheel] + Vec3::Y * risen);
                    Some(Landing {
                        entity,
                        travel: risen,
                        centre,
                        point: centre - up * (radius - short),
                        normal: up,
                    })
                };
                // Under the terrain, which is a surface and not a solid:
                // nothing is met from below it.
                let under_terrain = || {
                    let above = origin + up * OVERHEAD;
                    spatial
                        .cast_ray_predicate(above, down, OVERHEAD, true, &filter, &|entity| {
                            ground.terrain.contains(entity)
                        })
                        .map(|hit| hit.entity)
                };
                let hit = spatial.cast_shape(
                    shape,
                    origin,
                    // The cylinder's own axis is Y: laid along the axle.
                    steered * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                    down,
                    &ShapeCastConfig::from_max_distance(reach),
                    &filter,
                );
                let Some(hit) = hit else {
                    return under_terrain().and_then(buried);
                };
                if hit.distance <= INSIDE {
                    // The cast began inside something. If that is the
                    // ground the wheel stands in, the ground is found
                    // down the wheel's middle; a wall beside the tyre is
                    // not ground and is passed by.
                    let tread = radius - short;
                    let below = spatial.cast_ray(origin, down, reach + tread, true, &filter);
                    return match below {
                        None => under_terrain().and_then(buried),
                        Some(found) if found.distance <= INSIDE => buried(found.entity),
                        Some(found) => {
                            let normal = found.normal.try_normalize()?;
                            if normal.dot(up) < GROUND_LEAN {
                                return None;
                            }
                            let fallen = found.distance - tread;
                            let centre = origin - up * fallen;
                            Some(Landing {
                                entity: found.entity,
                                // No harder than a buried wheel: past
                                // its stop it would throw the body.
                                travel: (top - fallen - wheel.sink - flat).min(deepest),
                                centre,
                                point: centre - up * tread,
                                normal,
                            })
                        }
                    };
                }
                let normal = hit.normal1.try_normalize()?;
                if normal.dot(up) < GROUND_LEAN {
                    return None;
                }
                let centre = origin - up * hit.distance;
                // The cylinder touches flat ground all along its width and
                // the cast names any point of that line, a few millimetres
                // apart from step to step. The contact is taken in the
                // middle of the tread, straight under the normal.
                let spoke = (normal - axis * normal.dot(axis))
                    .try_normalize()
                    .unwrap_or(up);
                let point = centre - spoke * (radius - short);
                Some(Landing {
                    entity: hit.entity,
                    travel: (top - hit.distance - wheel.sink - flat).min(most),
                    centre,
                    point,
                    normal,
                })
            })
            .collect();

        // 3. The loads, axle by axle. The two axles of a bogie are one to
        // their springs: each side's beam carries the mean of its two
        // wheels' travel and shares what the spring makes between them.
        let mut loads = vec![0.0; gear.wheels.len()];
        let mut on_beams: Option<BeamTravel> = None;
        for (at_axle, axle) in chassis.axles.iter().enumerate() {
            let (left, right) = (axle.left, axle.right);
            let mut read = |wheel: usize| {
                let state = &mut gear.wheels[wheel];
                let landed = landings[wheel]
                    .as_ref()
                    .filter(|landing| landing.travel > -suspension.travel_down);
                match landed {
                    Some(landing) => {
                        let closing = -forces.velocity_at_point(landing.point).dot(up);
                        let rate = match state.last_travel {
                            Some(last) => (landing.travel - last) / dt,
                            None => closing,
                        };
                        state.grounded = true;
                        state.travel = landing.travel;
                        state.last_travel = Some(landing.travel);
                        (
                            landing.travel,
                            rate.clamp(-TRAVEL_SPEED, TRAVEL_SPEED),
                            closing.clamp(-TRAVEL_SPEED, TRAVEL_SPEED),
                        )
                    }
                    None => {
                        // Hanging at the end of its droop.
                        state.grounded = false;
                        state.travel = -suspension.travel_down;
                        state.last_travel = None;
                        (-suspension.travel_down, 0.0, 0.0)
                    }
                }
            };
            let (
                (left_travel, left_speed, left_closing),
                (right_travel, right_speed, right_closing),
            ) = (read(left), read(right));
            if let Some(mate) = chassis.bogie_mate(at_axle) {
                let travel = AxleTravel {
                    left: left_travel,
                    right: right_travel,
                    left_speed,
                    right_speed,
                    left_closing,
                    right_closing,
                };
                let Some(first) = on_beams.take() else {
                    // The axle ahead: wait for the one behind.
                    on_beams = Some(travel);
                    continue;
                };
                let ahead = &chassis.axles[mate];
                let wheels = [[ahead.left, axle.left], [ahead.right, axle.right]];
                let mass = |side: [usize; 2]| shares[side[0]] + shares[side[1]];
                let springs = (
                    Spring::of(mass(wheels[0]), ahead.frequency_hz, GRAVITY),
                    Spring::of(mass(wheels[1]), ahead.frequency_hz, GRAVITY),
                );
                let track = centres[ahead.right].x - centres[ahead.left].x;
                let side_force: f32 = wheels
                    .iter()
                    .flatten()
                    .map(|&wheel| gear.wheels[wheel].side_force)
                    .sum();
                let grounded = |wheel: usize| gear.wheels[wheel].grounded;
                let on_ground = wheels.map(|side| side.map(grounded));
                let each = beam_loads(
                    ahead,
                    suspension,
                    springs,
                    (first, travel),
                    wheels.map(|side| side.map(|wheel| shares[wheel])),
                    on_ground,
                    track,
                    side_force,
                    dt,
                );
                for (side, on) in wheels.iter().zip(each) {
                    loads[side[0]] = on[0];
                    loads[side[1]] = on[1];
                }
                continue;
            }
            let springs = (
                Spring::of(shares[left], axle.frequency_hz, GRAVITY),
                Spring::of(shares[right], axle.frequency_hz, GRAVITY),
            );
            let track = centres[right].x - centres[left].x;
            let side_force = gear.wheels[left].side_force + gear.wheels[right].side_force;
            let (on_left, on_right) = axle_loads(
                axle,
                suspension,
                springs,
                AxleTravel {
                    left: left_travel,
                    right: right_travel,
                    left_speed,
                    right_speed,
                    left_closing,
                    right_closing,
                },
                track,
                side_force,
                dt,
            );
            loads[left] = if gear.wheels[left].grounded {
                on_left
            } else {
                0.0
            };
            loads[right] = if gear.wheels[right].grounded {
                on_right
            } else {
                0.0
            };
        }

        // The jack: a prop under one corner, as long as it was when it
        // was put under and longer as it is wound up. It only pushes.
        match (supplies.jacked, &def.fittings) {
            (Some((wheel, raised)), Some(fittings)) => {
                let jack = &fittings.jack;
                let point = at + turn * def.jack_point(wheel);
                let reach = jack.height + jack.lift + JACK_REACH;
                if let Some(hit) = spatial.cast_ray(point, down, reach, true, &filter) {
                    let rest = *gear.jack_rest.get_or_insert(hit.distance.min(jack.height));
                    let length = rest + (jack.height + jack.lift - rest) * raised;
                    let short = length - hit.distance;
                    if short > 0.0 {
                        let mass = shares[wheel];
                        let stiffness = mass * GRAVITY / (jack.sag_mm * 0.001);
                        let damping = (stiffness * mass).sqrt();
                        let closing = -forces.velocity_at_point(point).dot(up);
                        let push = (stiffness * short + damping * closing)
                            .clamp(0.0, JACK_MOST * mass * GRAVITY);
                        forces.apply_force_at_point(up * push, point);
                    }
                }
            }
            _ => gear.jack_rest = None,
        }

        // 4. The driveline: what each wheel meets, then all of it stepped
        // together with the engine.
        let brake = brakes(def, chassis, controls);
        let tyres = &chassis.tyres;
        let mut axle_of = vec![&chassis.axles[0]; gear.wheels.len()];
        for axle in &chassis.axles {
            axle_of[axle.left] = axle;
            axle_of[axle.right] = axle;
        }
        let mut treads: Vec<Option<Tread>> = Vec::with_capacity(gear.wheels.len());
        for (at_wheel, wheel) in gear.wheels.iter_mut().enumerate() {
            let resting = shares[at_wheel] * GRAVITY;
            let load = loads[at_wheel];
            wheel.load = load;
            wheel.force = Vec3::ZERO;
            wheel.side_force = 0.0;
            let landing = landings[at_wheel]
                .as_ref()
                .filter(|_| wheel.grounded && load > 0.0);
            let tread = landing.and_then(|landing| {
                let (point, normal) = (landing.point, landing.normal);
                // The wheel's frame on the ground.
                let heading = turn * Quat::from_rotation_y(wheel.steer) * Vec3::NEG_Z;
                let ahead = (heading - normal * heading.dot(normal)).try_normalize()?;
                let aside = ahead.cross(normal);
                let (found, wetness) = ground.under(landing.entity, point);
                let grip = tyres.grip(found.unwrap_or(Surface::Tarmac));
                // Soft ground: the wheel settles in with its load.
                let sunk = grip.sink * (load / resting).min(1.0);
                wheel.sink += (sunk - wheel.sink) * (dt / SINK_TIME).min(1.0);
                let sink_share = if grip.sink > 0.0 {
                    (wheel.sink / grip.sink).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let rolling_share =
                    grip.rolling + wetness * grip.wet_rolling + sink_share * tyres.sink_resistance;
                let mut scale = (1.0 - wetness * (1.0 - grip.wet_grip))
                    * tyre::load_factor(tyres.load_sensitivity, load, resting);
                // The tyre as it is (handoff V7): worn tread tells on
                // wet and loose ground only, a flat everywhere.
                let tyre = supplies.tyres.get(at_wheel).copied().unwrap_or_default();
                let loose = match found {
                    Some(Surface::Tarmac) | None => wetness,
                    Some(_) => 1.0,
                };
                wheel.grip = if wheel.fitted { tyre.scale(loose) } else { 1.0 };
                scale *= wheel.grip;
                let (resist, contact_radius) = if wheel.fitted {
                    let rolling_share = rolling_share.max(tyre.rolling);
                    (brake[at_wheel] + rolling_share * load * radius, radius)
                } else {
                    // A bare drum does not roll: it drags.
                    scale *= tyres.drum_grip;
                    (f32::MAX, drum)
                };
                let over_ground = forces.velocity_at_point(point);
                Some(Tread {
                    landing,
                    grip: axle_of[at_wheel].grip(grip),
                    scale,
                    resist,
                    radius: contact_radius,
                    ahead,
                    aside,
                    forward: over_ground.dot(ahead),
                    sideways: over_ground.dot(aside),
                    found,
                    wetness,
                })
            });
            if tread.is_none() {
                // In the air: the wheel turns freely against its brake.
                wheel.centre = at + turn * (centres[at_wheel] - Vec3::Y * suspension.travel_down);
                wheel.point = wheel.centre - up * radius;
                wheel.normal = up;
                wheel.surface = None;
                wheel.anchor = None;
                wheel.stood = None;
                wheel.slip_ratio = 0.0;
                wheel.slip_angle = 0.0;
                wheel.sink = 0.0;
            }
            // A fitted wheel that has nothing under it while the terrain
            // is above it: for the debug panel, which says so in red
            // (handoff VT1c).
            let lost = tread.is_none() && wheel.fitted && {
                let above = wheel.centre + up * OVERHEAD;
                spatial
                    .cast_ray_predicate(above, down, OVERHEAD, true, &filter, &|entity| {
                        ground.terrain.contains(entity)
                    })
                    .is_some()
            };
            wheel.under_ground = if lost { wheel.under_ground + dt } else { 0.0 };
            treads.push(tread);
        }
        // Water round the wheels: each is dragged by the part of it
        // that is under, against its way through the water.
        if let Some(river) = ground.river.as_deref() {
            for tread in treads.iter().flatten() {
                let point = tread.landing.point;
                let Some(around) = river.at(point.xz()) else {
                    continue;
                };
                let under = around.surface - point.y;
                if under > 0.0 {
                    let flow = Vec3::new(around.flow.x, 0.0, around.flow.y);
                    let through = forces.velocity_at_point(point) - flow;
                    let drag = tyre::water_drag(tread.radius, under, through);
                    let middle = point + up * (0.5 * under.min(2.0 * tread.radius));
                    forces.apply_force_at_point(drag, middle);
                }
            }
        }
        let met: Vec<Wheel> = treads
            .iter()
            .enumerate()
            .map(|(at_wheel, tread)| match tread {
                Some(tread) => Wheel {
                    rolling: Some(Rolling {
                        grip: &tread.grip,
                        scale: tread.scale,
                        falloff: tyres.falloff,
                        spin_counts: tyres.spin_counts,
                        forward: tread.forward,
                        sideways: tread.sideways,
                        floor: tyres.low_speed.max(0.1),
                        load: loads[at_wheel],
                        radius: tread.radius,
                    }),
                    resist: tread.resist,
                    inertia: tyres.wheel_inertia,
                    stood: gear.wheels[at_wheel].stood,
                },
                None => Wheel {
                    rolling: None,
                    resist: brake[at_wheel],
                    inertia: tyres.wheel_inertia,
                    stood: None,
                },
            })
            .collect();
        let mut spins: Vec<f32> = gear.wheels.iter().map(|wheel| wheel.spin).collect();
        let crown = line::shaft_speed(chassis.shaft(), &spins);
        let (line, firing) = drivetrain.prepare(
            entity,
            chassis,
            controls,
            supplies,
            *auto,
            (speed, crown),
            dt,
            &mut told,
        );
        let motor = &chassis.powertrain.engine;
        let mut crank = drivetrain.crank;
        let ran = line::run(
            &line,
            &met,
            &mut spins,
            &mut crank,
            &mut |crank| engine::turn(motor, &firing, crank.speed, crank.angle, crank.turn),
            dt,
        );
        drivetrain.crank = crank;
        drivetrain.finish(entity, chassis, &line, &ran, dt, &mut told);

        // What can hold each wheel still: its own brake, and its share of
        // what holds the driveline (the handbrake, a stopped engine in
        // gear). The axles share that by the weight on them when they are
        // tied; an open differential gives each wheel half of its axle's,
        // and no more than its other wheel can stand against.
        let stands: Vec<f32> = met
            .iter()
            .enumerate()
            .map(|(at_wheel, wheel)| match &wheel.rolling {
                Some(rolling) => {
                    wheel.resist
                        + rolling.grip.long.peak * rolling.scale * loads[at_wheel] * rolling.radius
                }
                None => wheel.resist,
            })
            .collect();
        let held = drivetrain.holds(chassis, &line);
        let on = |axle: [usize; 2]| loads[axle[0]] + loads[axle[1]];
        // The axles it reaches: those of the driven shaft, and the front
        // one while it is locked to them. The last listed takes what the
        // others leave.
        let reached: Vec<[usize; 2]> = line
            .shaft()
            .chain(line.tied.then_some(line.front))
            .collect();
        let on_all: f32 = reached.iter().map(|&axle| on(axle)).sum();
        let mut holds: Vec<f32> = met.iter().map(|wheel| wheel.resist).collect();
        let mut left_over = 1.0;
        for (at_axle, &axle) in reached.iter().enumerate() {
            let share = if at_axle + 1 == reached.len() {
                left_over
            } else if on_all > 0.0 {
                on(axle) / on_all
            } else {
                1.0 / reached.len() as f32
            };
            left_over -= share;
            for (wheel, other) in [(axle[0], axle[1]), (axle[1], axle[0])] {
                holds[wheel] += (0.5 * held * share).min(stands[other]);
            }
        }

        // What the hold asks of each standing wheel along its heading, and
        // what it gets. The ground's hold on a standing tyre answers what
        // is asked of the wheel, and an open differential asks the same
        // torque of both its wheels: so the two of an axle hold with the
        // same force, but for what each one's own brake takes of the
        // difference, and neither with more than the other can stand
        // against. Asked for different forces (one side heavier with
        // someone aboard, one tyre at its grip's limit) they would turn
        // the differential against each other and let go.
        let pull = |mass: f32, speed: f32, drift: f32| {
            mass * (-HOLD_SPEED * speed - HOLD_DRIFT * drift / dt) / dt
        };
        // How much of the hold sideways a contact at `point` can take
        // (`HOLD_STEADY`).
        let in_roll = (body_inertia.inverse_tensor() * Vec3::Z).z;
        let centre = at + turn * balance.0;
        let steady = |point: Vec3| {
            let height = (centre - point).dot(up);
            let answers = 1.0 + body_mass.value() * height * height * in_roll;
            (HOLD_STEADY / answers).min(1.0).powi(2)
        };
        // For each standing wheel: the force asked, and the force held.
        let mut asks: Vec<Option<(f32, f32)>> = (0..gear.wheels.len())
            .map(|at_wheel| {
                let tread = treads[at_wheel].as_ref()?;
                if !ran.wheels[at_wheel].locked {
                    return None;
                }
                let point = tread.landing.point;
                let anchor = gear.wheels[at_wheel].anchor.unwrap_or(point);
                let along = (point - anchor).dot(tread.ahead);
                let asked = pull(loads[at_wheel] / GRAVITY, tread.forward, along);
                Some((asked, asked))
            })
            .collect();
        // Half of what its brake and rolling resistance hold: the loads
        // change from step to step, and with them what they hold.
        let own = |wheel: usize| {
            0.5 * met[wheel].resist / treads[wheel].as_ref().map_or(radius, |tread| tread.radius)
        };
        let pairs: Vec<[usize; 2]> = line.shaft().chain([line.front]).collect();
        for &[left, right] in &pairs {
            if let (Some((on_left, _)), Some((on_right, _))) = (asks[left], asks[right]) {
                let most = own(left).min(own(right));
                let mean = 0.5 * (on_left + on_right);
                let apart = (0.5 * (on_left - on_right)).clamp(-most, most);
                asks[left] = Some((mean + apart, mean + apart));
                asks[right] = Some((mean - apart, mean - apart));
            }
        }
        for (at_wheel, ask) in asks.iter_mut().enumerate() {
            let (Some((asked, held)), Some(tread)) = (ask.as_mut(), &treads[at_wheel]) else {
                continue;
            };
            // As far as what holds the wheel still allows, and the grip,
            // which the hold sideways shares.
            let most = holds[at_wheel] / tread.radius;
            *held = asked.clamp(-most, most);
            let point = tread.landing.point;
            let anchor = gear.wheels[at_wheel].anchor.unwrap_or(point);
            let across = (point - anchor).dot(tread.aside);
            let side = steady(point) * pull(loads[at_wheel] / GRAVITY, tread.sideways, across);
            let grip = tread.grip.lat.peak * tread.scale * loads[at_wheel];
            let both = held.hypot(side);
            if both > grip {
                *held *= grip / both;
            }
        }
        for &[left, right] in &pairs {
            if let (Some((_, on_left)), Some((_, on_right))) = (asks[left], asks[right]) {
                // Each brake takes its share of the difference.
                let most = 2.0 * own(left).min(own(right));
                let (less, more) = if on_left.abs() <= on_right.abs() {
                    (left, right)
                } else {
                    (right, left)
                };
                let (from, to) = (asks[less].unwrap().1, asks[more].unwrap().1);
                if let Some((_, held)) = asks[more].as_mut() {
                    *held = from + (to - from).clamp(-most, most);
                }
            }
        }

        for (at_wheel, wheel) in gear.wheels.iter_mut().enumerate() {
            let rolled = ran.wheels[at_wheel];
            wheel.spin = rolled.spin;
            wheel.angle += rolled.spin * dt;
            wheel.locked = rolled.locked;
            let Some(tread) = &treads[at_wheel] else {
                continue;
            };
            let load = loads[at_wheel];
            let (point, normal) = (tread.landing.point, tread.landing.normal);
            let (ahead, aside) = (tread.ahead, tread.aside);
            let (forward_speed, side_speed) = (tread.forward, tread.sideways);
            let (mut push, mut side) = (rolled.forward, rolled.sideways);

            // 5. Below about `low_speed` the tyre holds: it takes the
            // contact's speed off and pulls back to where it gripped, as
            // far as its grip (and, lengthwise, what holds the wheel
            // still) allows. A wheel that turns holds only sideways.
            let pace = forward_speed
                .hypot(side_speed)
                .max((rolled.spin * tread.radius).abs());
            let hold = 1.0 - smoothstep(0.5 * tyres.low_speed, 1.5 * tyres.low_speed, pace);
            if hold > 0.0 {
                // What the wheel carries now, people and cargo included.
                let mass = load / GRAVITY;
                let anchor = *wheel.anchor.get_or_insert(point);
                let drift = point - anchor;
                let (mut along, mut across) = (drift.dot(ahead), drift.dot(aside));
                let mut held_side = steady(point) * pull(mass, side_speed, across);
                let most = tread.grip.lat.peak * tread.scale * load;
                let held_push = if let Some((asked, held)) = asks[at_wheel] {
                    // Short of what was asked the tyre slips: the grip
                    // follows, a limit's stretch behind.
                    if held.abs() < asked.abs() {
                        along *= (held / asked).clamp(0.0, 1.0);
                    }
                    held
                } else {
                    along = 0.0;
                    push
                };
                let room = (most * most - held_push * held_push).max(0.0).sqrt();
                if held_side.abs() > room {
                    let kept = room / held_side.abs();
                    held_side *= kept;
                    across *= kept;
                }
                wheel.anchor = Some(point - ahead * along - aside * across);
                wheel.stood = rolled.locked.then_some((held_push, hold));
                push += (held_push - push) * hold;
                side += (held_side - side) * hold;
            } else {
                wheel.anchor = None;
                wheel.stood = None;
            }

            // 6. On the body.
            let force = normal * load + ahead * push + aside * side;
            forces.apply_force_at_point(force, point);
            wheel.force = force;
            wheel.side_force = (ahead * push + aside * side).dot(right);
            wheel.slip_ratio = rolled.slip_ratio;
            wheel.slip_angle = rolled.slip_angle;
            let flat = if wheel.fitted {
                supplies.tyres.get(at_wheel).map_or(0.0, |tyre| tyre.drop)
            } else {
                0.0
            };
            wheel.centre = tread.landing.centre - up * (wheel.sink + flat);
            wheel.point = point;
            wheel.normal = normal;
            wheel.surface = tread.found;
            wheel.wetness = tread.wetness;
        }

        // The air. It pushes on the body's shape, not on its mass: on the
        // centreline, at the height and station of the centre of mass. With
        // someone aboard on one side the centre of mass is off the
        // centreline, and drag put there, against wheels that drive along
        // the centreline, turned the vehicle towards whoever sat in it
        // (handoff V6: 9 N m at 60 km/h with a driver alone).
        let drag = 0.5 * AIR * chassis.aero.drag_coefficient * chassis.aero.frontal_area;
        let pressure = at + turn * Vec3::new(0.0, balance.0.y, balance.0.z);
        forces.apply_force_at_point(-drag * velocity.length() * velocity, pressure);

        gear.speed = speed;
        let accel = (velocity - gear.last_velocity) / dt / GRAVITY;
        gear.accel_g = Vec3::new(accel.dot(right), accel.dot(up), -accel.dot(forward));
        gear.last_velocity = velocity;
        gear.roll = (-right.y).asin();
        gear.pitch = forward.y.asin();
        gear.woke_with = *controls;
    }
    cost.time += started.elapsed();
    cost.vehicles += stepped;
    cost.steps += 1;
}
