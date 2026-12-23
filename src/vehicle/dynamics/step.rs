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
//! 4. Each wheel's tyre makes its forces from its slip and spins the
//!    wheel on; below walking pace the tyre holds the ground instead.
//! 5. Load and tyre forces are put on the body at the contact, with the
//!    air's drag at the centre of mass.
//!
//! The forces never wake a body: a parked vehicle sleeps, and it is the
//! controls that wake it (`super::wake_on_controls`).

use std::time::Instant;

use avian3d::prelude::*;
use bevy::{ecs::system::SystemParam, prelude::*};

use crate::{
    physics::{GRAVITY, GameLayer},
    world::terrain::{
        Surface, SurfaceTag, TerrainCollider,
        ground::{GroundMap, SurfaceWater},
        surface,
    },
};

use super::{
    super::{
        Vehicle,
        definition::{
            Definitions, VehicleDef,
            chassis::{Axle, Chassis, Driven},
        },
    },
    RunningGear, StepCost, VehicleControls, WheelState, steering,
    suspension::{AxleTravel, Spring, axle_loads},
    tyre::{self, Rolling},
    wheel_shares,
};

/// How far above the top of its travel a wheel's cast starts, metres: how
/// deep a tyre can be found in the ground beyond its bump stop.
const HEADROOM: f32 = 0.15;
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
/// A wheel carries no more than this many times its resting load as far
/// as the hold is concerned.
const HOLD_LOAD: f32 = 1.5;

/// What the ground is, for tyres.
#[derive(SystemParam)]
pub(super) struct Ground<'w, 's> {
    terrain: Query<'w, 's, (), With<TerrainCollider>>,
    tags: Query<'w, 's, &'static SurfaceTag>,
    map: Option<Res<'w, GroundMap>>,
    water: Option<Res<'w, SurfaceWater>>,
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
                .map(|map| surface::of_cell(map.cell_at(point.x, point.z)))
        } else {
            None
        };
        let wetness = self.water.as_ref().map_or(0.0, |water| {
            surface::wetness(surface.unwrap_or(Surface::Tarmac), water)
        });
        (surface, wetness)
    }
}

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

/// The torque (N m) at each wheel turning it forward, and the torque the
/// brakes can hold it with.
fn torques(
    def: &VehicleDef,
    chassis: &Chassis,
    controls: &VehicleControls,
    wheels: &[WheelState],
) -> (Vec<f32>, Vec<f32>) {
    let radius = def.wheels.radius;
    let weight = def.mass_kg * GRAVITY;
    let mut drive = vec![0.0; wheels.len()];
    let mut brake = vec![0.0; wheels.len()];
    let driven: Vec<_> = chassis
        .axles
        .iter()
        .filter(|axle| match axle.driven {
            Driven::Always => true,
            Driven::Selectable => controls.front_drive,
            Driven::Never => false,
        })
        .collect();
    if !driven.is_empty() && controls.throttle != 0.0 {
        let spin = driven
            .iter()
            .map(|axle| wheels[axle.left].spin + wheels[axle.right].spin)
            .sum::<f32>()
            / (2.0 * driven.len() as f32);
        // A push, cut back to the power at speed. An open differential:
        // each wheel of an axle gets the same torque, so one that spins
        // free runs the speed up and takes the push from the other.
        let push = chassis.drive.force_g * weight * radius;
        let power = chassis.drive.power_kw * 1000.0 / spin.abs().max(1e-3);
        let torque = controls.throttle.clamp(-1.0, 1.0) * push.min(power);
        for axle in &driven {
            for wheel in [axle.left, axle.right] {
                drive[wheel] = torque / (2.0 * driven.len() as f32);
            }
        }
    }
    let pedal = controls.brake.clamp(0.0, 1.0) * chassis.brakes.peak_g * weight * radius;
    let rear_axles = (chassis.axles.len() - 1).max(1) as f32;
    for (at, axle) in chassis.axles.iter().enumerate() {
        let share = if at == 0 {
            chassis.brakes.front_bias
        } else {
            (1.0 - chassis.brakes.front_bias) / rear_axles
        };
        let hand = if controls.handbrake && axle.handbrake {
            chassis.brakes.handbrake_g * weight * radius
        } else {
            0.0
        };
        for wheel in [axle.left, axle.right] {
            brake[wheel] = 0.5 * (pedal * share + hand);
        }
    }
    (drive, brake)
}

pub(super) fn step(
    time: Res<Time>,
    defs: Res<Definitions>,
    spatial: SpatialQuery,
    ground: Ground,
    mut cost: ResMut<StepCost>,
    mut vehicles: Query<(&Vehicle, &VehicleControls, &mut RunningGear, Forces), Without<Sleeping>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let started = Instant::now();
    // The ground and props: never a vehicle's own hulls.
    let filter = SpatialQueryFilter::from_mask([GameLayer::Terrain, GameLayer::Dynamic]);
    let mut stepped = 0;
    for (vehicle, controls, mut gear, mut forces) in &mut vehicles {
        let def = defs.get(vehicle.def);
        let Some(chassis) = &def.chassis else {
            continue;
        };
        stepped += 1;
        let gear = &mut *gear;
        let mut forces = forces.non_waking();
        let (at, turn) = (forces.position(), forces.rotation());
        let (right, up, forward) = (turn * Vec3::X, turn * Vec3::Y, turn * Vec3::NEG_Z);
        let Ok(down) = Dir3::new(-up) else {
            continue;
        };
        let velocity = forces.linear_velocity();
        let centres = &def.rig.wheel_centres;
        let suspension = &chassis.suspension;
        let (radius, drum) = (def.wheels.radius, chassis.tyres.drum_radius);

        // 1. Steering.
        let speed = velocity.dot(forward);
        gear.steer =
            steering::turn_towards(&chassis.steering, gear.steer, controls.steer, speed, dt);
        let wheelbase = (centres[chassis.axles[1].left].z - centres[chassis.axles[0].left].z).abs();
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
                let top = suspension.travel_up + HEADROOM;
                let reach = top + suspension.travel_down + short + wheel.sink.max(0.0) + 0.01;
                let steered = turn * Quat::from_rotation_y(wheel.steer);
                let axis = steered * Vec3::X;
                let origin = at + turn * (centres[at_wheel] + Vec3::Y * top);
                let hit = spatial.cast_shape(
                    shape,
                    origin,
                    // The cylinder's own axis is Y: laid along the axle.
                    steered * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                    down,
                    &ShapeCastConfig::from_max_distance(reach),
                    &filter,
                )?;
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
                    travel: top - hit.distance - wheel.sink,
                    centre,
                    point,
                    normal,
                })
            })
            .collect();

        // 3. The loads, axle by axle.
        let mut loads = vec![0.0; gear.wheels.len()];
        for axle in &chassis.axles {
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

        // 4. The tyres.
        let (drive, brake) = torques(def, chassis, controls, &gear.wheels);
        let tyres = &chassis.tyres;
        for (at_wheel, wheel) in gear.wheels.iter_mut().enumerate() {
            let resting = shares[at_wheel] * GRAVITY;
            let load = loads[at_wheel];
            wheel.load = load;
            wheel.force = Vec3::ZERO;
            wheel.side_force = 0.0;
            let landing = landings[at_wheel]
                .as_ref()
                .filter(|_| wheel.grounded && load > 0.0);
            let Some(landing) = landing else {
                // In the air: the wheel turns freely against its brake.
                wheel.centre = at + turn * (centres[at_wheel] - Vec3::Y * suspension.travel_down);
                wheel.point = wheel.centre - up * radius;
                wheel.normal = up;
                wheel.surface = None;
                wheel.anchor = None;
                wheel.slip_ratio = 0.0;
                wheel.slip_angle = 0.0;
                wheel.sink = 0.0;
                wheel.spin += dt * drive[at_wheel] / tyres.wheel_inertia;
                let slowed = dt * brake[at_wheel] / tyres.wheel_inertia;
                wheel.spin = if wheel.spin.abs() <= slowed {
                    0.0
                } else {
                    wheel.spin - slowed * wheel.spin.signum()
                };
                wheel.locked = wheel.spin == 0.0 && brake[at_wheel] > 0.0;
                wheel.angle += wheel.spin * dt;
                continue;
            };
            let (point, normal) = (landing.point, landing.normal);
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
            let (drive, resist, contact_radius) = if wheel.fitted {
                (
                    drive[at_wheel],
                    brake[at_wheel] + rolling_share * load * radius,
                    radius,
                )
            } else {
                // A bare drum does not roll: it drags.
                scale *= tyres.drum_grip;
                (0.0, f32::MAX, drum)
            };

            // The wheel's frame on the ground.
            let heading = turn * Quat::from_rotation_y(wheel.steer) * Vec3::NEG_Z;
            let Some(ahead) = (heading - normal * heading.dot(normal)).try_normalize() else {
                continue;
            };
            let aside = ahead.cross(normal);
            let over_ground = forces.velocity_at_point(point);
            let (forward_speed, side_speed) = (over_ground.dot(ahead), over_ground.dot(aside));
            let rolled = tyre::roll(
                wheel.spin,
                &Rolling {
                    grip,
                    scale,
                    falloff: tyres.falloff,
                    forward: forward_speed,
                    sideways: side_speed,
                    floor: tyres.low_speed.max(0.1),
                    load,
                    radius: contact_radius,
                    inertia: tyres.wheel_inertia,
                    drive,
                    resist,
                },
                dt,
            );
            let (mut push, mut side) = (rolled.forward, rolled.sideways);

            // Below about `low_speed` the tyre holds: it takes the
            // contact's speed off and pulls back to where it gripped, as
            // far as its grip (and, lengthwise, its brake) allows. A wheel
            // that turns holds only sideways.
            let pace = forward_speed
                .hypot(side_speed)
                .max((rolled.spin * contact_radius).abs());
            let hold = 1.0 - smoothstep(0.5 * tyres.low_speed, 1.5 * tyres.low_speed, pace);
            if hold > 0.0 {
                let mass = load.min(HOLD_LOAD * resting) / GRAVITY;
                let anchor = *wheel.anchor.get_or_insert(point);
                let drift = point - anchor;
                let (mut along, mut across) = (drift.dot(ahead), drift.dot(aside));
                let pull = |speed: f32, drift: f32| {
                    mass * (-HOLD_SPEED * speed - HOLD_DRIFT * drift / dt) / dt
                };
                let mut held_side = pull(side_speed, across);
                let mut held_push = if rolled.locked {
                    let most = resist / contact_radius;
                    pull(forward_speed, along).clamp(-most, most)
                } else {
                    along = 0.0;
                    push
                };
                let most = grip.lat.peak * scale * load;
                let asked = held_push.hypot(held_side);
                if asked > most {
                    // Slipping: the grip follows, a limit's stretch behind.
                    let kept = most / asked;
                    held_side *= kept;
                    across *= kept;
                    if rolled.locked {
                        held_push *= kept;
                        along *= kept;
                    }
                }
                wheel.anchor = Some(point - ahead * along - aside * across);
                push += (held_push - push) * hold;
                side += (held_side - side) * hold;
            } else {
                wheel.anchor = None;
            }

            // 5. On the body.
            let force = normal * load + ahead * push + aside * side;
            forces.apply_force_at_point(force, point);
            wheel.force = force;
            wheel.side_force = (ahead * push + aside * side).dot(right);
            wheel.spin = rolled.spin;
            wheel.angle += rolled.spin * dt;
            wheel.slip_ratio = rolled.slip_ratio;
            wheel.slip_angle = rolled.slip_angle;
            wheel.locked = rolled.locked;
            wheel.centre = landing.centre - up * wheel.sink;
            wheel.point = point;
            wheel.normal = normal;
            wheel.surface = found;
            wheel.wetness = wetness;
        }

        // The transfer case has no differential: with the front axle
        // engaged the two propeller shafts turn as one, so what one axle
        // spins ahead of the other goes to the other.
        let coupled: Vec<&Axle> = chassis
            .axles
            .iter()
            .filter(|axle| match axle.driven {
                Driven::Always => true,
                Driven::Selectable => controls.front_drive,
                Driven::Never => false,
            })
            .collect();
        if coupled.len() > 1 {
            let of = |wheels: &[WheelState], axle: &Axle| {
                0.5 * (wheels[axle.left].spin + wheels[axle.right].spin)
            };
            let shared = coupled
                .iter()
                .map(|axle| of(&gear.wheels, axle))
                .sum::<f32>()
                / coupled.len() as f32;
            for axle in coupled {
                let change = shared - of(&gear.wheels, axle);
                for wheel in [axle.left, axle.right] {
                    // A locked brake or a bare drum does not turn.
                    if gear.wheels[wheel].fitted && !gear.wheels[wheel].locked {
                        gear.wheels[wheel].spin += change;
                    }
                }
            }
        }

        // The air.
        let drag = 0.5 * AIR * chassis.aero.drag_coefficient * chassis.aero.frontal_area;
        forces.apply_force(-drag * velocity.length() * velocity);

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
