/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How plants are drawn: the vertex attributes the models carry for the
//! wind, the plant material and the materials of the bark and leaf sets.

mod attributes;
mod material;
mod surfaces;

use bevy::prelude::*;

pub use attributes::{ATTRIBUTE_LEAF, ATTRIBUTE_PIVOT, ATTRIBUTE_WIND};
pub use material::PlantMaterial;
pub use surfaces::{PlantSurfaces, SurfaceAssets};

pub(super) fn build(app: &mut App) {
    material::build(app);
    app.init_resource::<PlantSurfaces>();
}
