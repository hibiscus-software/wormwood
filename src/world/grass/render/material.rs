/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The grass material: one instance shared by every patch, so Bevy batches
//! them all. Static values sit in the uniform; values that change every
//! frame (camera, wind) live in a storage buffer, because changing the
//! material asset would re-extract every patch (see decision 0003).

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

const SHADER: &str = "shaders/grass/grass.wesl";
const PREPASS_SHADER: &str = "shaders/grass/prepass.wesl";
/// Main-pass depth bias (depth units and slope factor), see `specialize`.
const MAIN_PASS_DEPTH_BIAS: i32 = 16;
const MAIN_PASS_SLOPE_BIAS: f32 = 2.0;

/// Values fixed for a terrain and a quality tier. Layout matches
/// `GrassParams` in `shaders/grass/bindings.wesl`.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct GrassParams {
    /// World XZ of patch (0, 0)'s corner.
    pub patch_origin: Vec2,
    /// World XZ of the ground map's corner, and 1 / its size in metres.
    pub map_origin: Vec2,
    pub map_inv_size: f32,
    /// Heightfield samples per side and metres between them.
    pub heightfield_side: u32,
    pub heightfield_spacing: f32,
    /// Slots in the densest patch mesh.
    pub slots: u32,
    pub seed: u32,
    /// Thinning: full density out to `near`, nothing past `far`.
    pub near: f32,
    pub far: f32,
}

/// Per-frame values, as floats (`GrassFrame` in the shader): the main
/// camera's position and the angle one of its pixels spans (radians), the
/// wind, the player's push and the water on the blades (x the soak, y the
/// film).
pub fn frame_data(
    camera: Vec3,
    pixel_angle: f32,
    wind: [f32; 12],
    body: BodyPush,
    water: Vec4,
) -> Vec<f32> {
    let mut data = Vec::with_capacity(28);
    data.extend_from_slice(&[camera.x, camera.y, camera.z, pixel_angle]);
    data.extend_from_slice(&wind);
    data.extend_from_slice(&body.now.to_array());
    data.extend_from_slice(&body.previous.to_array());
    data.extend_from_slice(&water.to_array());
    data
}

/// The player's feet (xyz) and push radius (w), now and last frame. A
/// radius of zero pushes nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct BodyPush {
    pub now: Vec4,
    pub previous: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct GrassMaterial {
    #[uniform(0)]
    pub params: GrassParams,
    #[storage(1, read_only)]
    pub frame: Handle<ShaderBuffer>,
    #[texture(2, sample_type = "float", filterable = false)]
    pub heightfield: Handle<Image>,
    #[texture(3)]
    #[sampler(4)]
    pub ground_map: Handle<Image>,
    #[texture(5)]
    #[sampler(6)]
    pub gusts: Handle<Image>,
    #[texture(7)]
    #[sampler(8)]
    pub blade_albedo: Handle<Image>,
    #[texture(9)]
    pub blade_dry: Handle<Image>,
    #[texture(10)]
    pub blade_normal: Handle<Image>,
    #[texture(11)]
    pub blade_pack: Handle<Image>,
}

impl Material for GrassMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The same two attributes in every pass: slot (u, v, index) and
        // (t, side).
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
        ])?];
        // Blades are seen from both sides.
        descriptor.primitive.cull_mode = None;
        // The main pass draws where the prepass depth is >= its own. The
        // two passes build the blade in different shader modules, and a
        // rounding difference that puts the main pass a hair farther
        // rejects the blade and leaves the pixel uncoloured (black); on
        // thin, swaying blades that flickers. Nudge the main pass towards
        // the camera (reverse-Z: positive bias is nearer).
        if descriptor.label.as_deref() == Some("opaque_mesh_pipeline")
            && let Some(depth) = descriptor.depth_stencil.as_mut()
        {
            depth.bias.constant = MAIN_PASS_DEPTH_BIAS;
            depth.bias.slope_scale = MAIN_PASS_SLOPE_BIAS;
        }
        // Light through the blades (Bevy's second diffuse lobe).
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment
                .shader_defs
                .push("STANDARD_MATERIAL_DIFFUSE_TRANSMISSION".into());
        }
        Ok(())
    }
}
