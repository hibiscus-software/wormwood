/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A wet body, and the hull as cover from the rain (handoff V10, step
//! 5). The hull's meshes are made `Wettable` as props are, by the name
//! of their material in the model: darker and glossier with the water
//! on surfaces. A material the data does not name stays dry: the cab's
//! inside under its top, the lenses (whose materials the lamps change).
//!
//! Rain fell through a vehicle: nothing of it was `RainCover`. The
//! meshes of the materials the data names as cover now are, so the
//! rain's cover map has the hull and the top in it and no streak or
//! splash is drawn under them.

use std::collections::HashMap;

use bevy::{gltf::GltfMaterialName, prelude::*};

use crate::{
    vehicle::{
        Vehicle,
        definition::{Definitions, effects::WetDef},
    },
    weather::precipitation::occlusion::RainCover,
    world::Wettable,
};

/// What a mesh of this material is to the rain: the share of its colour
/// it loses soaked if it gets wet at all, and whether it is cover.
pub fn role(wet: &WetDef, material: &str) -> (Option<f32>, bool) {
    (
        wet.materials
            .iter()
            .find(|(name, _)| name == material)
            .map(|(_, porosity)| *porosity),
        wet.cover.iter().any(|name| name == material),
    )
}

/// The colour and the roughness each material had dry, when it was
/// first seen: levels and finishes may share one, and it is written to
/// as it gets wet.
#[derive(Default)]
pub(super) struct Dry(HashMap<AssetId<StandardMaterial>, (Color, f32)>);

type NewMesh<'a> = (
    Entity,
    &'a GltfMaterialName,
    &'a MeshMaterial3d<StandardMaterial>,
);

/// Marks the meshes of a vehicle's levels as they are spawned.
pub(super) fn mark(
    mut commands: Commands,
    defs: Res<Definitions>,
    materials: Res<Assets<StandardMaterial>>,
    mut dry: Local<Dry>,
    new: Query<NewMesh, Added<GltfMaterialName>>,
    parents: Query<&ChildOf>,
    vehicles: Query<&Vehicle>,
) {
    for (entity, name, material) in &new {
        let Some(vehicle) = parents
            .iter_ancestors(entity)
            .find_map(|above| vehicles.get(above).ok())
        else {
            continue;
        };
        let Some(effects) = &defs.get(vehicle.def).effects else {
            continue;
        };
        let (porosity, cover) = role(&effects.wet, &name.0);
        if let Some(porosity) = porosity
            && let Some(found) = materials.get(material.id())
        {
            let (dry_color, dry_roughness) = *dry
                .0
                .entry(material.id())
                .or_insert((found.base_color, found.perceptual_roughness));
            commands.entity(entity).insert(Wettable {
                dry_color,
                dry_roughness,
                porosity,
            });
        }
        if cover {
            commands.entity(entity).insert(RainCover);
        }
    }
}
