/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The plant material: bark and leaves, lit by Bevy's PBR functions (see
//! `assets/shaders/vegetation/plant.wesl`). One material per surface (a
//! bark or a leaf set), shared by every plant that wears it.

use bevy::{
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};

const SHADER: &str = "shaders/vegetation/plant.wesl";
const PREPASS_SHADER: &str = "shaders/vegetation/plant_prepass.wesl";

/// The opacity below which a leaf texel is cut away.
pub const LEAF_CUTOFF: f32 = 0.5;

/// Uniform block shared with `plant.wesl`. Field order matters.
#[derive(ShaderType, Clone, Copy, Debug)]
pub struct PlantParams {
    /// Linear multiplier on the albedo. `w` is unused.
    pub colour: Vec4,
    /// x: 1 for leaves, 0 for bark. y: the share of light that passes
    /// through a leaf. z: multiplier on the roughness. w: the opacity
    /// below which a leaf is cut away.
    pub surface: Vec4,
}

/// Bark: albedo (sRGB), normal (BC5, OpenGL) and a pack of R ambient
/// occlusion, G roughness, B height. Leaves: the same over the leaf atlas,
/// with a pack of R roughness, G thickness, B opacity.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[bind_group_data(PlantKey)]
pub struct PlantMaterial {
    #[uniform(0)]
    pub params: PlantParams,
    #[texture(1)]
    #[sampler(2)]
    pub albedo: Handle<Image>,
    #[texture(3)]
    pub normal: Handle<Image>,
    #[texture(4)]
    pub pack: Handle<Image>,
    /// Leaves are cut out of their cards and seen from both sides.
    pub leaf: bool,
}

/// What the pipeline depends on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PlantKey {
    leaf: bool,
}

impl From<&PlantMaterial> for PlantKey {
    fn from(material: &PlantMaterial) -> Self {
        Self {
            leaf: material.leaf,
        }
    }
}

impl Material for PlantMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.leaf {
            AlphaMode::Mask(LEAF_CUTOFF)
        } else {
            AlphaMode::Opaque
        }
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.leaf {
            descriptor.primitive.cull_mode = None;
            // Light through the leaves (Bevy's second diffuse lobe).
            if let Some(fragment) = descriptor.fragment.as_mut() {
                fragment
                    .shader_defs
                    .push("STANDARD_MATERIAL_DIFFUSE_TRANSMISSION".into());
            }
        }
        Ok(())
    }
}

pub(super) fn build(app: &mut App) {
    app.add_plugins(MaterialPlugin::<PlantMaterial>::default());
}
