/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How plants are drawn: the vertex attributes the models carry for the
//! wind, the plant material and the materials of the bark and leaf sets,
//! the impostors, and the levels of detail that tie them together.

mod attributes;
mod impostor;
mod lod;
mod material;
mod surfaces;

use bevy::prelude::*;

pub use attributes::{ATTRIBUTE_LEAF, ATTRIBUTE_PIVOT, ATTRIBUTE_WIND};
pub use impostor::ImpostorMaterial;
pub use lod::{ImpostorCache, Plant, PlantSpawner};
pub use material::PlantMaterial;
pub use surfaces::PlantSurfaces;

pub(super) fn build(app: &mut App) {
    material::build(app);
    impostor::build(app);
    lod::build(app);
    app.init_resource::<surfaces::PlantSurfaces>();
}
