/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the body hits. A contact of one of the body's hulls that begins
//! with a closing speed above the least damages what lies behind where
//! it struck: the radiator and the headlamps at the front, the sump or
//! a tank underneath, nothing mechanical at the sides and the rear. The
//! wheels have no hulls: a wheel's own knock is read from its
//! suspension (`step::tick`).

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    super::{
        Parts, Vehicle,
        definition::{Definitions, VehicleDef, parts::Role},
    },
    Event, tell,
};

/// Where the body was struck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Front,
    Rear,
    Left,
    Right,
    Under,
    Top,
    /// A road wheel, thrown up by what it met.
    Wheel(usize),
}

impl Zone {
    /// The zone a blow lands in, from the way it pushes on the body and
    /// where it lands, both in the body's own frame (forward is -Z).
    /// What lands below the axles' line is the underside's, whichever
    /// way it pushes: a rock the sump or an axle runs onto.
    pub fn of(push: Vec3, at: Vec3, axles_y: f32) -> Self {
        if at.y < axles_y && push.y > -0.5 {
            return Zone::Under;
        }
        let size = push.abs();
        if size.y >= size.x && size.y >= size.z {
            if push.y > 0.0 { Zone::Under } else { Zone::Top }
        } else if size.z >= size.x {
            if push.z > 0.0 {
                Zone::Front
            } else {
                Zone::Rear
            }
        } else if push.x > 0.0 {
            Zone::Left
        } else {
            Zone::Right
        }
    }
}

/// Damages what lies behind a blow of `kmh` closing speed in `zone`,
/// struck `side` metres to the right of the centreline.
pub fn strike(
    def: &VehicleDef,
    parts: &mut Parts,
    zone: Zone,
    kmh: f32,
    side: f32,
    events: &mut Vec<Event>,
) {
    let Some(wear) = &def.wear else {
        return;
    };
    let rates = &wear.impacts;
    if kmh < rates.least_kmh {
        return;
    }
    events.push(Event::Impact(zone, kmh));
    match zone {
        Zone::Front => {
            // The radiator first.
            let slot = def
                .fittings
                .as_ref()
                .and_then(|fittings| fittings.role(Role::Radiator));
            if let Some(fit) = slot.and_then(|slot| parts.slots[slot].as_mut()) {
                let lost = rates.radiator_per_kmh * (kmh - rates.least_kmh);
                fit.condition = (fit.condition - 100.0 * lost).max(0.0);
            }
            // Then the headlamps, the one on the struck side sooner.
            let sure = (kmh - rates.lamp_from) / (rates.lamp_sure - rates.lamp_from);
            for lamp in 0..2 {
                let near = (side < 0.0) == (lamp == 0);
                let chance = if near || sure >= 1.0 {
                    sure
                } else {
                    0.6 * sure
                };
                if chance > 0.0 && !parts.wear.lamps_broken[lamp] && parts.wear.chance() < chance {
                    parts.wear.lamps_broken[lamp] = true;
                    events.push(Event::LampBroken(lamp));
                }
            }
            if kmh > rates.engine_from {
                let lost = rates.engine_per_kmh * (kmh - rates.engine_from);
                parts.wear.engine = (parts.wear.engine - lost).max(0.0);
            }
        }
        Zone::Under => {
            if parts.wear.chance() < rates.under_chance {
                if parts.wear.chance() < 0.5 {
                    parts.wear.oil_leak = parts.wear.oil_leak.max(rates.oil_leak_lps);
                } else {
                    parts.wear.fuel_leak[usize::from(side > 0.0)] = true;
                }
            }
        }
        Zone::Rear | Zone::Left | Zone::Right | Zone::Top | Zone::Wheel(_) => {}
    }
}

pub(super) fn build(app: &mut App) {
    // After the physics step: the contacts that began in it are there
    // with the speed they closed at.
    app.add_systems(FixedPostUpdate, strikes.after(PhysicsSystems::Last));
}

/// Reads the contacts that have just begun on vehicles' hulls.
fn strikes(
    mut begun: MessageReader<CollisionStart>,
    collisions: Collisions,
    defs: Res<Definitions>,
    mut vehicles: Query<(&Vehicle, &GlobalTransform, &mut Parts)>,
    mut commands: Commands,
) {
    for contact in begun.read() {
        let Some(pair) = collisions.get(contact.collider1, contact.collider2) else {
            continue;
        };
        // The hardest point of the contact.
        let Some((manifold, point)) = pair
            .manifolds
            .iter()
            .flat_map(|manifold| manifold.points.iter().map(move |point| (manifold, point)))
            .min_by(|a, b| a.1.normal_speed.total_cmp(&b.1.normal_speed))
        else {
            continue;
        };
        let kmh = -point.normal_speed * 3.6;
        // The normal points from the first shape to the second: what
        // pushes on the first is against it.
        for (body, push) in [
            (contact.body1, -manifold.normal),
            (contact.body2, manifold.normal),
        ] {
            let Some(entity) = body else {
                continue;
            };
            let Ok((vehicle, place, mut parts)) = vehicles.get_mut(entity) else {
                continue;
            };
            let def = defs.get(vehicle.def);
            let (_, turn, at) = place.to_scale_rotation_translation();
            let inverse = turn.inverse();
            let struck = inverse * (point.point - at);
            let axles_y = def
                .rig
                .wheel_centres
                .iter()
                .map(|centre| centre.y)
                .fold(f32::MAX, f32::min);
            let zone = Zone::of(inverse * push, struck, axles_y);
            let side = struck.x;
            let mut events = Vec::new();
            let mut next = parts.clone();
            strike(def, &mut next, zone, kmh, side, &mut events);
            if !events.is_empty() {
                *parts = next;
                commands.queue(move |world: &mut World| tell(world, entity, &events));
            }
        }
    }
}
