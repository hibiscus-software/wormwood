/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Drawing what a vehicle's physics sees: its collision shapes where the
//! pose puts them, its centre of mass, and each wheel's travel, contact
//! and forces.

use std::collections::HashMap;

use bevy::prelude::*;

use super::{
    super::{
        RunningGear, Vehicle, VehiclePose,
        access::seat_frame,
        definition::{DefId, Definitions, Shape, access::TargetRig},
    },
    panel::Panel,
};

/// Metres of arrow for a newton of force.
const FORCE_SCALE: f32 = 1.0 / 5000.0;

/// Lines drawn over the vehicle they belong to.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct VehicleGizmos;

pub(super) fn build(app: &mut App) {
    app.init_gizmo_group::<VehicleGizmos>()
        .add_systems(Startup, set_up_gizmos)
        .add_systems(
            PostUpdate,
            draw.after(TransformSystems::Propagate)
                .run_if(|panel: Res<Panel>| panel.draw),
        );
}

fn set_up_gizmos(mut store: ResMut<GizmoConfigStore>) {
    let config = store.config_mut::<VehicleGizmos>().0;
    // In front of the body the shapes are inside of.
    config.depth_bias = -1.0;
    config.line.width = 1.5;
}

/// The corners of a shape, in its node's space.
fn corners(shape: &Shape) -> Vec<Vec3> {
    match shape {
        Shape::Hull(points) => points.clone(),
        Shape::Box(half) => (0..8)
            .map(|i| {
                let sign = |bit: u32| if i >> bit & 1 == 0 { -1.0 } else { 1.0 };
                *half * Vec3::new(sign(0), sign(1), sign(2))
            })
            .collect(),
    }
}

/// The edges of the convex hull of `points`: the pairs of points that
/// two faces of different facing share.
pub fn hull_edges(points: &[Vec3]) -> Vec<(Vec3, Vec3)> {
    const NEAR: f32 = 1e-4;
    let mut facing: HashMap<(usize, usize), Vec<Vec3>> = HashMap::new();
    let count = points.len();
    for i in 0..count {
        for j in i + 1..count {
            for k in j + 1..count {
                let Some(mut normal) = (points[j] - points[i])
                    .cross(points[k] - points[i])
                    .try_normalize()
                else {
                    continue;
                };
                let heights = points.iter().map(|point| (point - points[i]).dot(normal));
                let (low, high) = heights.fold((0.0f32, 0.0f32), |(low, high), height| {
                    (low.min(height), high.max(height))
                });
                // A face has every other point on one side of it.
                if low < -NEAR && high > NEAR {
                    continue;
                }
                if high > NEAR {
                    normal = -normal;
                }
                for edge in [(i, j), (j, k), (i, k)] {
                    let seen = facing.entry(edge).or_default();
                    if seen.iter().all(|other| other.dot(normal) < 1.0 - NEAR) {
                        seen.push(normal);
                    }
                }
            }
        }
    }
    facing
        .into_iter()
        .filter(|(_, normals)| normals.len() >= 2)
        .map(|((a, b), _)| (points[a], points[b]))
        .collect()
}

/// The edges of each shape of each definition, worked out once.
type EdgeCache = HashMap<(DefId, usize), Vec<(Vec3, Vec3)>>;

fn draw(
    mut gizmos: Gizmos<VehicleGizmos>,
    defs: Res<Definitions>,
    vehicles: Query<(
        &Vehicle,
        &VehiclePose,
        &GlobalTransform,
        Option<&RunningGear>,
    )>,
    mut edges: Local<EdgeCache>,
) {
    let (target, seat) = (Color::srgb(0.4, 1.0, 0.5), Color::srgb(0.6, 0.7, 1.0));
    let body = Color::srgb(1.0, 0.85, 0.2);
    let panel = Color::srgb(1.0, 0.5, 0.15);
    let floor = Color::srgb(0.2, 0.9, 1.0);
    let centre = Color::srgb(1.0, 0.2, 0.9);
    let (touching, hanging) = (Color::srgb(0.3, 1.0, 0.3), Color::srgb(1.0, 0.25, 0.2));
    let (load, grip) = (Color::srgb(0.3, 0.6, 1.0), Color::srgb(1.0, 1.0, 1.0));
    for (vehicle, pose, place, gear) in &vehicles {
        let def = defs.get(vehicle.def);
        for (at, &node) in def.rig.collision.iter().enumerate() {
            let Some(shape) = &def.model.nodes[node].shape else {
                continue;
            };
            let lines = edges
                .entry((vehicle.def, at))
                .or_insert_with(|| hull_edges(&corners(shape)));
            let name = &def.collision[at];
            let colour = if name.contains("floor") {
                floor
            } else if name.starts_with("col_body") {
                body
            } else {
                panel
            };
            let to_world = *place * pose.to_root(def, node);
            for (a, b) in lines.iter() {
                gizmos.line(
                    to_world.transform_point(*a),
                    to_world.transform_point(*b),
                    colour,
                );
            }
        }
        // What the look can rest on: the shapes that are targets are
        // drawn above; here the spheres, and each seat with the way it
        // faces.
        for (reached, _) in &def.access.interactions {
            if let TargetRig::Sphere(node, radius, _, offset) = *reached {
                let at = place.transform_point(pose.to_root(def, node).transform_point(offset));
                gizmos.sphere(Isometry3d::from_translation(at), radius, target);
            }
        }
        for at in 0..def.seats.len() {
            let frame = seat_frame(def, at);
            let hips = place.transform_point(frame.translation);
            let ahead = place
                .affine()
                .transform_vector3(frame.rotation * Vec3::NEG_Z);
            gizmos.arrow(hips, hips + ahead * 0.35, seat);
        }
        let com = place.transform_point(def.centre_of_mass());
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let arm = place.affine().transform_vector3(axis) * 0.25;
            gizmos.line(com - arm, com + arm, centre);
        }
        for wheel in gear.iter().flat_map(|gear| &gear.wheels) {
            let colour = if wheel.grounded { touching } else { hanging };
            gizmos.line(wheel.centre, wheel.point, colour);
            let across = place.affine().transform_vector3(Vec3::X) * 0.12;
            gizmos.line(wheel.point - across, wheel.point + across, colour);
            if !wheel.grounded {
                continue;
            }
            // The forces as arrows, a metre for each 5 kN: the load along
            // the ground's normal and the tyre's grip in its plane.
            let along = wheel.normal * wheel.force.dot(wheel.normal);
            gizmos.arrow(wheel.point, wheel.point + along * FORCE_SCALE, load);
            gizmos.arrow(
                wheel.point,
                wheel.point + (wheel.force - along) * FORCE_SCALE,
                grip,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_has_twelve_edges() {
        let edges = hull_edges(&corners(&Shape::Box(Vec3::new(1.0, 0.5, 2.0))));
        assert_eq!(edges.len(), 12);
        // No diagonal across a face: every edge runs along one axis.
        for (a, b) in edges {
            let along = (b - a).abs();
            assert_eq!(
                [along.x, along.y, along.z]
                    .iter()
                    .filter(|&&v| v > 1e-6)
                    .count(),
                1
            );
        }
    }
}
