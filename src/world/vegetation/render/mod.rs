/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How plants are drawn: the vertex attributes the models carry for the
//! wind, the plant material and the materials of the bark and leaf sets,
//! the impostors, the levels of detail that tie them together, and the far
//! wood that stands for the plants too far off to be in the world.

mod attributes;
mod far;
mod impostor;
mod lod;
mod material;
mod surfaces;

use bevy::prelude::*;

pub use attributes::{ATTRIBUTE_LEAF, ATTRIBUTE_PIVOT, ATTRIBUTE_WIND};
pub use far::{FarLayers, FarWood, cards as far_cards, mesh as far_mesh, shortest as far_shortest};
pub use impostor::ImpostorMaterial;
#[cfg(test)]
pub use impostor::{Extent, ImpostorIndex};
pub use lod::{ImpostorCache, Plant, PlantSpawner};
pub use material::PlantMaterial;
pub use surfaces::PlantSurfaces;

pub(super) fn build(app: &mut App) {
    material::build(app);
    impostor::build(app);
    far::build(app);
    lod::build(app);
    app.init_resource::<surfaces::PlantSurfaces>();
}
