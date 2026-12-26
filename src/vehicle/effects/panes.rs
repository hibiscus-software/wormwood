/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Glass as cover from the rain (handoff V8, step 0). Glass writes no
//! depth, so the rain's cover view saw nothing where a windshield is and
//! rain fell through it onto the dashboard. Each pane of the data's
//! `glass.panes` is a flat four-cornered outline already: here each gets
//! a mesh of it that only the cover view draws (it is on [`COVER_LAYER`] and
//! not on layer 0, so no camera of the game shows it and no light casts
//! its shadow). The glass's own materials are not touched.
//!
//! A pane that is part of a panel that moves by turning a part (a door,
//! a cab that tilts, a windshield that folds) is carried with that
//! part's node: its cover is where the glass is.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::RenderLayers,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::{
    vehicle::{
        Vehicle, VehiclePose,
        definition::{Definitions, VehicleDef, effects::Pane},
    },
    weather::precipitation::occlusion::COVER_LAYER,
};

/// The mesh that keeps the rain off under one pane: which of the
/// vehicle's panes it is. A child of the vehicle.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaneCover(pub usize);

/// A pane's four corners at rest, in the vehicle's frame, in order
/// round its edge.
pub fn corners(pane: &Pane) -> [Vec3; 4] {
    let (right, up) = (pane.right() * pane.half.0, pane.up() * pane.half.1);
    let at = pane.at();
    [
        at - right - up,
        at + right - up,
        at + right + up,
        at - right + up,
    ]
}

/// The pane's outline at rest as a mesh, in the vehicle's frame. (Not
/// one square stretched to fit: a pane's two edges need not be square
/// to each other.)
fn outline(pane: &Pane) -> Mesh {
    let corners = corners(pane);
    let normal = pane.right().cross(pane.up()).normalize_or(Vec3::Z);
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        corners.map(|corner| corner.to_array()).to_vec(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![normal.to_array(); 4])
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

/// The node a pane moves with: that of the first part its panel turns.
/// None for a pane that is fixed to the hull, and for one whose panel
/// plays a clip.
pub fn carried_by(def: &VehicleDef, pane: &Pane) -> Option<usize> {
    let panel = def.panel(pane.panel.as_ref()?)?;
    let (part, ..) = *def.access.panels.get(panel)?.parts.first()?;
    def.rig.parts.get(part).copied()
}

/// How far a pane's cover has gone from where it is at rest under a
/// pose, in the vehicle's frame: nowhere for a pane fixed to the hull.
pub fn placed(def: &VehicleDef, pane: &Pane, pose: &VehiclePose) -> Transform {
    let Some(node) = carried_by(def, pane) else {
        return Transform::IDENTITY;
    };
    let was = def.model.to_root(node, |_, rest| *rest).compute_affine();
    let now = pose.to_root(def, node).compute_affine();
    Transform::from_matrix(Mat4::from(now * was.inverse()))
}

/// The one material every pane's cover is drawn with.
#[derive(Default)]
pub(super) struct Drawn(Option<Handle<StandardMaterial>>);

/// Gives each new vehicle a cover for each pane of its glass.
pub(super) fn spawn(
    mut commands: Commands,
    defs: Res<Definitions>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut drawn: Local<Drawn>,
    new: Query<(Entity, &Vehicle, &VehiclePose), Added<Vehicle>>,
) {
    for (entity, vehicle, pose) in &new {
        let def = defs.get(vehicle.def);
        let Some(effects) = &def.effects else {
            continue;
        };
        let material = drawn.0.get_or_insert_with(|| {
            // Seen from above whichever way the glass faces.
            materials.add(StandardMaterial {
                unlit: true,
                double_sided: true,
                cull_mode: None,
                ..default()
            })
        });
        for (at, pane) in effects.glass.panes.iter().enumerate() {
            commands.spawn((
                PaneCover(at),
                Name::new("Glass rain cover"),
                Mesh3d(meshes.add(outline(pane))),
                MeshMaterial3d(material.clone()),
                RenderLayers::layer(COVER_LAYER),
                NotShadowCaster,
                placed(def, pane, pose),
                ChildOf(entity),
            ));
        }
    }
}

/// Keeps each cover on its glass as the doors, the cab and the
/// windshield move.
pub(super) fn follow(
    defs: Res<Definitions>,
    vehicles: Query<(&Vehicle, &VehiclePose, &Children), Changed<VehiclePose>>,
    mut covers: Query<(&PaneCover, &mut Transform)>,
) {
    for (vehicle, pose, children) in &vehicles {
        let def = defs.get(vehicle.def);
        let Some(effects) = &def.effects else {
            continue;
        };
        for child in children.iter() {
            let Ok((cover, mut transform)) = covers.get_mut(child) else {
                continue;
            };
            let Some(pane) = effects.glass.panes.get(cover.0) else {
                continue;
            };
            let now = placed(def, pane, pose);
            if *transform != now {
                *transform = now;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::access::panels::posed;

    /// Every vehicle with glass gets a cover for each pane, seen by the
    /// rain's view and by nothing else, and a pane of a door, of a cab
    /// that tilts or of a windshield that folds goes with it.
    #[test]
    fn each_pane_has_a_cover_that_moves_with_its_glass() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .insert_resource(Definitions::load())
            .add_systems(Update, (spawn, follow).chain());
        let ids: Vec<_> = app
            .world()
            .resource::<Definitions>()
            .iter()
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            let def = app.world().resource::<Definitions>().get(id).clone();
            let vehicle = app
                .world_mut()
                .spawn((Vehicle { def: id, finish: 0 }, VehiclePose::rest(&def)))
                .id();
            app.update();
            let covers = |app: &mut App| -> Vec<(usize, Transform, RenderLayers)> {
                let mut found: Vec<_> = app
                    .world_mut()
                    .query::<(&PaneCover, &Transform, &RenderLayers, &ChildOf)>()
                    .iter(app.world())
                    .filter(|(.., parent)| parent.parent() == vehicle)
                    .map(|(cover, at, layers, _)| (cover.0, *at, layers.clone()))
                    .collect();
                found.sort_by_key(|(pane, ..)| *pane);
                found
            };
            let at_rest = covers(&mut app);
            let Some(effects) = &def.effects else {
                assert!(at_rest.is_empty(), "{}: a wreck has no glass", def.id);
                continue;
            };
            let panes = &effects.glass.panes;
            assert_eq!(at_rest.len(), panes.len(), "{}", def.id);
            assert!(!panes.is_empty(), "{}", def.id);
            for (pane, at, layers) in &at_rest {
                assert!(layers.intersects(&RenderLayers::layer(COVER_LAYER)));
                assert!(
                    !layers.intersects(&RenderLayers::layer(0)),
                    "{}: no camera of the game draws it",
                    def.id
                );
                // At rest it lies on the pane: its corners are the
                // pane's.
                let mesh = outline(&panes[*pane]);
                let drawn = mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .and_then(|found| found.as_float3())
                    .unwrap();
                for (corner, local) in corners(&panes[*pane]).iter().zip(drawn) {
                    let drawn = at.transform_point(Vec3::from_array(*local));
                    assert!(drawn.distance(*corner) < 1e-4, "{}: {drawn}", def.id);
                }
            }
            // Open every panel: a pane that is carried moves, one that
            // is fixed to the hull stays.
            let open = {
                let mut pose = VehiclePose::rest(&def);
                for panel in 0..def.panels.len() {
                    posed(&def, &mut pose, panel, 1.0);
                }
                pose
            };
            *app.world_mut().get_mut::<VehiclePose>(vehicle).unwrap() = open;
            app.update();
            let moved = covers(&mut app);
            let mut carried = 0;
            for ((pane, was, _), (_, now, _)) in at_rest.iter().zip(&moved) {
                let goes = carried_by(&def, &panes[*pane]).is_some();
                carried += usize::from(goes);
                let corner = corners(&panes[*pane])[0];
                assert_eq!(
                    was.transform_point(corner)
                        .distance(now.transform_point(corner))
                        > 0.01,
                    goes,
                    "{}: pane {pane}",
                    def.id
                );
            }
            println!(
                "{}: {} panes, {carried} carried by a door, a cab or a folding screen",
                def.id,
                panes.len()
            );
            assert!(
                carried > 0,
                "{}: its door glass goes with its doors",
                def.id
            );
        }
    }
}
