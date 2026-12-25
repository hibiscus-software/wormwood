/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The tuft material: one instance shared by every tuft patch. It reads
//! the blades' per-frame buffer (camera, wind, the water on the leaves),
//! the heightfield, the ground map and the tuft field, takes its vertices
//! from the piece buffer and its surface from the meadow's three texture
//! arrays.

use bevy::{
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};

const SHADER: &str = "shaders/grass/tuft.wesl";
const PREPASS_SHADER: &str = "shaders/grass/tuft_prepass.wesl";
/// The cut-out's threshold: the importer scales each sheet's alpha so
/// that its own cut lands here.
pub const ALPHA_CUTOFF: f32 = 0.4;
/// Main-pass depth bias, as the blades' (`render::material`).
const MAIN_PASS_DEPTH_BIAS: i32 = 16;
const MAIN_PASS_SLOPE_BIAS: f32 = 2.0;

/// Values fixed for a terrain, a tier and a day. Layout matches
/// `TuftParams` in `shaders/grass/tuft_bindings.wesl`.
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct TuftParams {
    /// World XZ of the terrain's corner: patch (0, 0)'s, the ground
    /// map's and the field's.
    pub origin: Vec2,
    /// Ground map texels to the metre, and per side.
    pub ground_texels_per_metre: f32,
    pub ground_side: u32,
    /// Heightfield samples per side and metres between them.
    pub heightfield_side: u32,
    pub heightfield_spacing: f32,
    /// Field texels per side.
    pub field_side: u32,
    pub seed: u32,
    /// Slots to a patch: tall, flowers, leafy.
    pub slots: UVec4,
    /// How far each class is drawn, metres.
    pub range: Vec4,
    /// The share of each flower in bloom (yellow, white and blue,
    /// poppies), and in w how far the year's grass has dried, 0 to 1.
    pub season: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct TuftMaterial {
    #[uniform(0)]
    pub params: TuftParams,
    #[storage(1, read_only)]
    pub frame: Handle<ShaderBuffer>,
    #[texture(2, sample_type = "float", filterable = false)]
    pub heightfield: Handle<Image>,
    #[texture(3)]
    pub ground_map: Handle<Image>,
    #[texture(4)]
    pub field: Handle<Image>,
    #[texture(5)]
    #[sampler(6)]
    pub gusts: Handle<Image>,
    #[storage(7, read_only)]
    pub pieces: Handle<ShaderBuffer>,
    #[texture(8, dimension = "2d_array")]
    #[sampler(9)]
    pub colour: Handle<Image>,
    #[texture(10, dimension = "2d_array")]
    pub normal: Handle<Image>,
    #[texture(11, dimension = "2d_array")]
    pub pack: Handle<Image>,
}

impl Material for TuftMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }

    // Cut out: the prepass and the shadow passes run the fragment shader
    // that cuts.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(ALPHA_CUTOFF)
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The same two attributes in every pass: slot (u, v, index) and
        // (corner, class).
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
        ])?];
        // Cards are seen from both sides.
        descriptor.primitive.cull_mode = None;
        // The main pass draws where the prepass depth is its own; the two
        // build the vertex in different modules, and a hair's difference
        // leaves a swaying card's pixels black (see the blades). Bevy
        // gives the cut-out pass the opaque pass's label.
        if descriptor.label.as_deref() == Some("opaque_mesh_pipeline")
            && let Some(depth) = descriptor.depth_stencil.as_mut()
        {
            depth.bias.constant = MAIN_PASS_DEPTH_BIAS;
            depth.bias.slope_scale = MAIN_PASS_SLOPE_BIAS;
        }
        // Light through the leaves (Bevy's second diffuse lobe).
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment
                .shader_defs
                .push("STANDARD_MATERIAL_DIFFUSE_TRANSMISSION".into());
        }
        Ok(())
    }
}
