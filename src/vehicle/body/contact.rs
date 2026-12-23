/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! **PLACEHOLDER ground contact, for handoff V1 only. Handoff V2
//! (suspension and tyres) replaces this file.**
//!
//! One ray down the body's own vertical from each wheel centre. Where it
//! finds ground within the tyre's radius, a spring and damper push the body
//! up along the ground's normal, and a hold keeps the wheel from sliding:
//! a damped spring back to where the wheel first stood, good for a share
//! (`hold`) of the wheel's load and slipping beyond it. There is no tyre
//! model: nothing rolls, steers or grips.
//!
//! The springs are set by the frequency of the body bouncing on them, so
//! each wheel's stiffness is in proportion to the share of the weight it
//! carries and all sink by the same `g / w^2` under the vehicle at rest.
//! The spring's free length is the radius plus that, so at rest the wheel
//! centres are one radius above the ground: the jeep stands level with
//! the axle clearance the model was built with.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::physics::{GRAVITY, GameLayer};

use super::super::{
    Vehicle,
    definition::{Definitions, VehicleDef},
    pose::VehiclePose,
};

/// One wheel's contact, as of the last physics step. Read by the debug
/// drawing.
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelContact {
    /// The wheel centre, world space.
    pub centre: Vec3,
    /// Where the ray ends: on the ground, or at its full reach.
    pub end: Vec3,
    pub grounded: bool,
    /// The force along the ground's normal, newtons.
    pub load: f32,
    /// Where the hold is anchored.
    anchor: Option<Vec3>,
}

/// The contacts of a vehicle's wheels, in the definition's order.
#[derive(Component, Clone, Debug, Default)]
pub struct WheelContacts(pub Vec<WheelContact>);

impl WheelContacts {
    pub fn new(wheels: usize) -> Self {
        Self(vec![WheelContact::default(); wheels])
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(FixedUpdate, wheel_contact);
}

/// The mass each wheel carries at rest on level ground, kilograms: the
/// split nearest to equal that balances the centre of mass.
pub fn wheel_shares(def: &VehicleDef, centres: &[Vec3]) -> Vec<f32> {
    let com = def.centre_of_mass();
    let count = centres.len() as f32;
    // Loads a + b x + c z with the three balances (sum, moment about Z,
    // moment about X) as equations for a, b, c.
    let (mut sx, mut sz, mut sxx, mut sxz, mut szz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for centre in centres {
        sx += centre.x;
        sz += centre.z;
        sxx += centre.x * centre.x;
        sxz += centre.x * centre.z;
        szz += centre.z * centre.z;
    }
    let balance = Mat3::from_cols(
        Vec3::new(count, sx, sz),
        Vec3::new(sx, sxx, sxz),
        Vec3::new(sz, sxz, szz),
    );
    if balance.determinant().abs() < 1e-6 {
        return vec![def.mass_kg / count; centres.len()];
    }
    let abc = balance.inverse() * (def.mass_kg * Vec3::new(1.0, com.x, com.z));
    centres
        .iter()
        .map(|centre| (abc.x + abc.y * centre.x + abc.z * centre.z).max(0.0))
        .collect()
}

fn wheel_contact(
    defs: Res<Definitions>,
    spatial: SpatialQuery,
    mut bodies: Query<
        (
            &Vehicle,
            &VehiclePose,
            &Transform,
            &mut WheelContacts,
            Forces,
        ),
        Without<Sleeping>,
    >,
) {
    // The ground and props: never the vehicle's own hulls.
    let filter = SpatialQueryFilter::from_mask([GameLayer::Terrain, GameLayer::Dynamic]);
    for (vehicle, pose, transform, mut contacts, mut forces) in &mut bodies {
        let def = defs.get(vehicle.def);
        let Some(contact) = def.contact else {
            continue;
        };
        let mut forces = forces.non_waking();
        let omega = std::f32::consts::TAU * contact.frequency_hz;
        let free = def.wheels.radius + GRAVITY / (omega * omega);
        let reach = def.wheels.radius + contact.reach.max(free - def.wheels.radius);
        let centres: Vec<Vec3> = def
            .rig
            .wheels
            .iter()
            .map(|&(node, _)| pose.to_root(def, node).translation)
            .collect();
        let shares = wheel_shares(def, &centres);
        let down = transform.rotation * Vec3::NEG_Y;
        let Ok(ray) = Dir3::new(down) else {
            continue;
        };
        for ((wheel, local), mass) in contacts.0.iter_mut().zip(&centres).zip(&shares) {
            let centre = transform.transform_point(*local);
            wheel.centre = centre;
            wheel.load = 0.0;
            let hit = spatial
                .cast_ray(centre, ray, reach, true, &filter)
                .filter(|hit| hit.distance < free);
            let Some(hit) = hit else {
                wheel.grounded = false;
                wheel.anchor = None;
                wheel.end = centre + down * reach;
                continue;
            };
            let point = centre + down * hit.distance;
            let normal = hit.normal.normalize_or(Vec3::Y);
            let velocity = forces.velocity_at_point(point);
            let stiffness = mass * omega * omega;
            let damping = 2.0 * contact.damping_ratio * mass * omega;
            // The spring never pulls the wheel down.
            let load = (stiffness * (free - hit.distance) + damping * velocity.dot(down)).max(0.0);
            // The hold: back towards the anchor, in the ground's plane.
            let anchor = *wheel.anchor.get_or_insert(point);
            let flat = |v: Vec3| v - normal * v.dot(normal);
            let offset = flat(point - anchor);
            let mut hold = -stiffness * offset - 2.0 * mass * omega * flat(velocity);
            let limit = contact.hold * load;
            if hold.length() > limit {
                hold = hold.clamp_length_max(limit);
                // Slipping: the anchor follows, a limit's stretch behind.
                wheel.anchor =
                    Some(point - offset.clamp_length_max(limit / stiffness.max(f32::EPSILON)));
            }
            forces.apply_force_at_point(normal * load + hold, point);
            wheel.grounded = true;
            wheel.load = load;
            wheel.end = point;
        }
    }
}
