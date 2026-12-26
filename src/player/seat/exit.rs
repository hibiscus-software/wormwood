/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where someone getting out of a seat can stand: beside one of the
//! seat's doors, on ground a body can stand on, with room for the whole
//! standing capsule.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    character::skeleton::BodyMeasurements,
    physics::GameLayer,
    player::{BodyShape, Form, Movement},
    vehicle::{Definitions, Panels, Vehicle, access::WAY_IN, body::VehicleCollider},
};

/// The ground is looked for from this far above the vehicle's own ground
/// to this far below it, metres.
const PROBE_UP: f32 = 1.5;
const PROBE_DOWN: f32 = 1.5;
/// Ground steeper than this is not stood on (the normal's height).
const LEVEL_ENOUGH: f32 = 0.7;
/// The capsule is tried this far above the ground found, metres.
const CLEAR_OF_GROUND: f32 = 0.06;

/// The first of a seat's ways out, from `start` on, with somewhere free
/// to stand: which way and where. `free` says where the feet would be
/// for a standing place, if there is room there.
pub fn first_free(
    doors: &[(usize, Vec2)],
    start: usize,
    mut free: impl FnMut(Vec2) -> Option<Vec3>,
) -> Option<(usize, Vec3)> {
    doors
        .iter()
        .enumerate()
        .skip(start)
        .find_map(|(way, &(_, stand))| Some((way, free(stand)?)))
}

/// Finds the way out of a seat for someone: which of its doors and where
/// the feet go, in the vehicle's frame.
pub(super) fn find(
    In((who, vehicle, seat, start)): In<(Entity, Entity, usize, usize)>,
    spatial: SpatialQuery,
    defs: Res<Definitions>,
    movement: Res<Movement>,
    vehicles: Query<(&Vehicle, &Transform, &Panels)>,
    bodies: Query<&BodyMeasurements>,
    hulls: Query<(), With<VehicleCollider>>,
) -> Option<(usize, Vec3)> {
    let (data, place, panels) = vehicles.get(vehicle).ok()?;
    let measurements = bodies.get(who).ok()?;
    let body = |stance: f32| {
        BodyShape::new(
            &movement,
            measurements,
            Form::Upright {
                height: movement.capsule_height(measurements, stance),
            },
        )
        .collider()
    };
    let (standing, crouched) = (body(0.0), body(1.0));
    let filter =
        SpatialQueryFilter::from_mask(GameLayer::player_query_mask()).with_excluded_entities([who]);
    let into = place.compute_affine().inverse();
    let def = defs.get(data.def);
    let rig = def.access.seats.get(seat)?;
    // The ways are tried in order, one call each.
    let mut way = start;
    first_free(&rig.doors, start, |stand| {
        let (panel, _) = rig.doors[way];
        let kind = rig.kinds[way];
        way += 1;
        if let Some(floor) = kind.floor {
            // Aboard: on the vehicle's own floor, upright where there
            // is the height for it and crouched where there is not
            // (under a bed's cover).
            let feet = place.transform_point(Vec3::new(stand.x, floor, stand.y));
            let at = feet + place.rotation * Vec3::Y * CLEAR_OF_GROUND;
            return [&standing, &crouched]
                .into_iter()
                .any(|shape| {
                    spatial
                        .shape_intersections(shape, at, place.rotation, &filter)
                        .is_empty()
                })
                .then(|| into.transform_point3(feet));
        }
        // A way that does not open by itself is one only while open.
        if !kind.opens && panels.fraction(panel) < WAY_IN {
            return None;
        }
        let above = place.transform_point(Vec3::new(stand.x, 0.0, stand.y)) + Vec3::Y * PROBE_UP;
        let hit = spatial.cast_ray(above, Dir3::NEG_Y, PROBE_UP + PROBE_DOWN, true, &filter)?;
        // Not onto a vehicle, not onto a bank.
        if hulls.contains(hit.entity) || hit.normal.y < LEVEL_ENOUGH {
            return None;
        }
        let feet = above - Vec3::Y * hit.distance;
        spatial
            .shape_intersections(
                &standing,
                feet + Vec3::Y * CLEAR_OF_GROUND,
                Quat::IDENTITY,
                &filter,
            )
            .is_empty()
            .then(|| into.transform_point3(feet))
    })
}

/// Whether someone has the room to stand upright with their feet at
/// `feet`.
pub(super) fn upright(
    In((who, feet)): In<(Entity, Vec3)>,
    spatial: SpatialQuery,
    movement: Res<Movement>,
    bodies: Query<&BodyMeasurements>,
) -> bool {
    let Ok(measurements) = bodies.get(who) else {
        return true;
    };
    let standing = BodyShape::new(
        &movement,
        measurements,
        Form::Upright {
            height: movement.capsule_height(measurements, 0.0),
        },
    )
    .collider();
    let filter =
        SpatialQueryFilter::from_mask(GameLayer::player_query_mask()).with_excluded_entities([who]);
    spatial
        .shape_intersections(
            &standing,
            feet + Vec3::Y * CLEAR_OF_GROUND,
            Quat::IDENTITY,
            &filter,
        )
        .is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::jeep_def;

    /// Getting out tries the seat's own door, then the other side of the
    /// row; the folding seats have the tailgate only.
    #[test]
    fn exit_placement_finds_free_ground() {
        let def = jeep_def();
        let doors = |seat: &str| &def.access.seats[def.seat(seat).unwrap()].doors;
        let panel = |id: &str| def.panel(id).unwrap();
        let feet = |stand: Vec2| Some(Vec3::new(stand.x, 0.0, stand.y));

        // Nothing in the way: the driver's own door.
        let (way, to) = first_free(doors("driver"), 0, feet).unwrap();
        assert_eq!(doors("driver")[way].0, panel("door_fl"));
        assert!(to.x < -1.0, "outside the driver's door");

        // A wall along the left side: out of the passenger's door.
        let walled = |stand: Vec2| feet(stand).filter(|at| at.x > 0.0);
        let (way, to) = first_free(doors("driver"), 0, walled).unwrap();
        assert_eq!(doors("driver")[way].0, panel("door_fr"));
        assert!(to.x > 1.0);
        let (way, _) = first_free(doors("rear_left"), 0, walled).unwrap();
        assert_eq!(doors("rear_left")[way].0, panel("door_rr"));
        // The middle of the bench goes left first, and right when it
        // must.
        assert_eq!(doors("rear_middle")[0].0, panel("door_rl"));
        let (way, _) = first_free(doors("rear_middle"), 0, walled).unwrap();
        assert_eq!(doors("rear_middle")[way].0, panel("door_rr"));

        // The cargo seats leave by the tailgate.
        let (way, to) = first_free(doors("fold_left"), 0, feet).unwrap();
        assert_eq!(doors("fold_left")[way].0, panel("tailgate"));
        assert!(to.z > 2.0, "behind the vehicle");

        // Boxed in all round: no way out.
        assert_eq!(first_free(doors("driver"), 0, |_| None), None);
        // A door that would not open is passed over.
        let (way, _) = first_free(doors("driver"), 1, feet).unwrap();
        assert_eq!(doors("driver")[way].0, panel("door_fr"));
        assert_eq!(first_free(doors("fold_left"), 1, feet), None);
    }
}
