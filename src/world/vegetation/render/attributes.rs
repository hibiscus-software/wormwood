/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Vertex attributes written by `tools/gen_trees` (its `mesh` module is the
//! other end of this contract).

use bevy::{mesh::MeshVertexAttribute, render::render_resource::VertexFormat};

/// Height on the plant (0 to 1), distance along the limb from its pivot
/// over the limb's length, flutter weight, limb phase (0 to 1).
pub const ATTRIBUTE_WIND: MeshVertexAttribute =
    MeshVertexAttribute::new("Vegetation_Wind", 0x7765_6700_0001, VertexFormat::Float32x4);

/// Where the limb leaves the trunk (xyz, model space) and its stiffness.
pub const ATTRIBUTE_PIVOT: MeshVertexAttribute = MeshVertexAttribute::new(
    "Vegetation_Pivot",
    0x7765_6700_0002,
    VertexFormat::Float32x4,
);

/// The base of the leaf blade (xyz, model space) and the leaf's rank
/// (0 to 1; -1 on wood). Leaves with a rank above the wanted density are
/// dropped.
pub const ATTRIBUTE_LEAF: MeshVertexAttribute =
    MeshVertexAttribute::new("Vegetation_Leaf", 0x7765_6700_0003, VertexFormat::Float32x4);
