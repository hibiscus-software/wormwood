/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Who sits where, and what they weigh. A vehicle knows its occupants
//! only as an entity and a mass at a seat: each is added to the body at
//! the seat's socket, so that a full jeep sits lower, leans more and
//! takes longer to stop.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::super::{
    Vehicle,
    cargo::Cargo,
    definition::{Definitions, VehicleDef},
    parts::{Parts, part_loads},
};

/// Someone in a seat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Occupant {
    pub who: Entity,
    /// Body and everything carried, kg.
    pub mass_kg: f32,
}

/// A vehicle's seats, one for each of its definition's `seats`.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct Occupants(pub Vec<Option<Occupant>>);

impl Occupants {
    pub fn empty(def: &VehicleDef) -> Self {
        Self(vec![None; def.seats.len()])
    }

    pub fn is_free(&self, seat: usize) -> bool {
        self.0.get(seat).is_some_and(Option::is_none)
    }

    /// The seat someone is in.
    pub fn seat_of(&self, who: Entity) -> Option<usize> {
        self.0
            .iter()
            .position(|seat| seat.is_some_and(|occupant| occupant.who == who))
    }

    /// Puts someone in a free seat, out of whichever they were in. False
    /// when the seat is taken.
    pub fn take(&mut self, seat: usize, who: Entity, mass_kg: f32) -> bool {
        if !self.is_free(seat) {
            return false;
        }
        self.leave(who);
        self.0[seat] = Some(Occupant { who, mass_kg });
        true
    }

    /// Takes someone out. True when they were in.
    pub fn leave(&mut self, who: Entity) -> bool {
        let seat = self.seat_of(who);
        if let Some(seat) = seat {
            self.0[seat] = None;
        }
        seat.is_some()
    }

    pub fn mass(&self) -> f32 {
        self.0
            .iter()
            .flatten()
            .map(|occupant| occupant.mass_kg)
            .sum()
    }
}

/// Where a seat's occupant is in the vehicle's frame: the hips at the
/// socket (moved by the seating's `hip_offset` and the seat's own), turned
/// the way the seat faces. Its -Z is ahead of the occupant.
pub fn seat_frame(def: &VehicleDef, seat: usize) -> Transform {
    let socket = def
        .model
        .to_root(def.access.seats[seat].node, |_, rest| *rest)
        .translation;
    let rotation = Quat::from_rotation_y(def.seats[seat].facing.to_radians());
    let offset = def
        .seating
        .map_or(Vec3::ZERO, |seating| Vec3::from(seating.hip_offset))
        + Vec3::from(def.seats[seat].pose.hips);
    // The offset is given with x to the occupant's left and z ahead.
    let offset = rotation * Vec3::new(-offset.x, offset.y, -offset.z);
    Transform::from_translation(socket + offset).with_rotation(rotation)
}

/// A body with loads added.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loaded {
    pub mass: f32,
    pub centre: Vec3,
    /// About `centre`, in the vehicle's frame.
    pub inertia: Mat3,
}

/// What a point mass `offset` from an axis point adds to the inertia
/// there.
fn point(mass: f32, offset: Vec3) -> Mat3 {
    let d = offset;
    let along = Mat3::from_cols(d * d.x, d * d.y, d * d.z);
    (Mat3::IDENTITY * d.length_squared() - along) * mass
}

/// The definition's body with point loads (place in the vehicle's frame,
/// kg) added.
pub fn loaded(def: &VehicleDef, loads: impl Iterator<Item = (Vec3, f32)> + Clone) -> Loaded {
    let (kerb, at) = (def.mass_kg, def.centre_of_mass());
    let mass = kerb + loads.clone().map(|(_, kg)| kg).sum::<f32>();
    let centre = (at * kerb + loads.clone().map(|(place, kg)| place * kg).sum::<Vec3>()) / mass;
    let inertia = loads.fold(
        Mat3::from_diagonal(def.inertia()) + point(kerb, at - centre),
        |sum, (place, kg)| sum + point(kg, place - centre),
    );
    Loaded {
        mass,
        centre,
        inertia,
    }
}

/// The loads the occupants make.
pub fn occupant_loads<'a>(
    def: &'a VehicleDef,
    occupants: &'a Occupants,
) -> impl Iterator<Item = (Vec3, f32)> + Clone + 'a {
    occupants
        .0
        .iter()
        .enumerate()
        .filter_map(|(seat, occupant)| {
            occupant.map(|occupant| (seat_frame(def, seat).translation, occupant.mass_kg))
        })
}

/// A body and who is aboard it.
type Laden<'a> = (
    Entity,
    &'a Vehicle,
    &'a Occupants,
    Option<&'a Parts>,
    Option<&'a Cargo>,
    &'a mut Mass,
    &'a mut CenterOfMass,
    &'a mut AngularInertia,
);

/// Who is aboard has changed, or what is fitted and poured in, or what
/// is carried.
type Reladen = Or<(Changed<Occupants>, Changed<Parts>, Changed<Cargo>)>;

/// Gives the body the mass of whoever is aboard, of what is fitted to
/// it and poured into it and of what it carries (handoff V8), when any
/// of them changes.
pub(in crate::vehicle) fn carry(
    mut commands: Commands,
    defs: Res<Definitions>,
    mut vehicles: Query<Laden, Reladen>,
) {
    for (entity, vehicle, occupants, parts, cargo, mut mass, mut centre, mut inertia) in
        &mut vehicles
    {
        let def = defs.get(vehicle.def);
        let fitted = parts
            .map(|parts| part_loads(def, parts))
            .unwrap_or_default();
        let carried = cargo.map_or(&[][..], |cargo| &cargo.loads[..]);
        let body = loaded(
            def,
            occupant_loads(def, occupants)
                .chain(fitted.iter().copied())
                .chain(carried.iter().copied()),
        );
        if mass.0 == body.mass && centre.0 == body.centre {
            continue;
        }
        mass.0 = body.mass;
        centre.0 = body.centre;
        *inertia = AngularInertia::try_from_mat3(body.inertia)
            .unwrap_or_else(|_| AngularInertia::new(def.inertia()));
        // A sleeping body would hang where it is with the new weight.
        commands.queue_handled(WakeBody(entity), bevy::ecs::error::ignore);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::jeep_def;

    /// A seat holds one; taking another moves you; leaving frees it.
    #[test]
    fn a_seat_holds_one() {
        let def = jeep_def();
        let mut seats = Occupants::empty(&def);
        assert_eq!(seats.0.len(), 7);
        let mut world = World::new();
        let (a, b) = (world.spawn_empty().id(), world.spawn_empty().id());
        let (driver, passenger) = (def.seat("driver").unwrap(), def.seat("passenger").unwrap());
        assert!(seats.take(driver, a, 90.0));
        assert!(!seats.take(driver, b, 85.0), "an occupied seat is refused");
        assert!(seats.take(passenger, b, 85.0));
        assert_eq!(seats.seat_of(a), Some(driver));
        // Moving across frees the seat left.
        assert!(seats.leave(b));
        assert!(seats.take(passenger, a, 90.0));
        assert!(seats.is_free(driver) && seats.seat_of(a) == Some(passenger));
        assert_eq!(seats.mass(), 90.0);
        assert!(seats.leave(a) && !seats.leave(a));
        assert_eq!(seats.mass(), 0.0);
    }

    /// Mass goes on at the seat and comes off again.
    #[test]
    fn mass_is_added_and_removed() {
        let def = jeep_def();
        let mut seats = Occupants::empty(&def);
        let empty = loaded(&def, occupant_loads(&def, &seats));
        assert_eq!(empty.mass, def.mass_kg);
        assert!(empty.centre.distance(def.centre_of_mass()) < 1e-5);
        assert!(
            (empty.inertia.to_cols_array_2d()[1][1] - def.inertia().y).abs() < 1e-2,
            "an empty jeep is the definition's"
        );
        let who = World::new().spawn_empty().id();
        seats.take(def.seat("driver").unwrap(), who, 92.0);
        let one = loaded(&def, occupant_loads(&def, &seats));
        assert_eq!(one.mass, def.mass_kg + 92.0);
        assert!(one.centre.x < empty.centre.x, "the driver sits to the left");
        assert!(
            one.centre.y > empty.centre.y,
            "and above the centre of mass"
        );
        let turned = one.inertia.to_cols_array_2d();
        assert!(turned[0][0] > def.inertia().x && turned[2][2] > def.inertia().z);
        // The tensor stays symmetric, which the physics asks of it.
        assert!((turned[0][1] - turned[1][0]).abs() < 1e-3);
        seats.leave(who);
        assert_eq!(loaded(&def, occupant_loads(&def, &seats)), empty);
    }

    /// The folding seats face each other across the bed.
    #[test]
    fn folding_seats_face_inward() {
        let def = jeep_def();
        let left = seat_frame(&def, def.seat("fold_left").unwrap());
        let right = seat_frame(&def, def.seat("fold_right").unwrap());
        assert!(left.translation.x < 0.0 && right.translation.x > 0.0);
        assert!((left.rotation * Vec3::NEG_Z).x > 0.99);
        assert!((right.rotation * Vec3::NEG_Z).x < -0.99);
        let driver = seat_frame(&def, def.seat("driver").unwrap());
        assert!((driver.rotation * Vec3::NEG_Z).z < -0.99);
    }
}
