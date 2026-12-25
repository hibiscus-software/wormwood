/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Impostors, the far level of detail: one upright card per plant showing
//! the plant as `tools/bake_impostors` drew it from the viewer's side (see
//! `assets/shaders/vegetation/impostor.wesl`).
//!
//! The baker's index (`assets/models/vegetation/impostors.ron`) says which
//! plants have one and what part of space their views show; the views
//! themselves are the textures of the current tier under
//! `assets/textures/vegetation/impostors/`. A plant without either keeps
//! its mid mesh to the distance where it is hidden.

use std::fs;

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSamplerDescriptor},
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    platform::collections::HashMap,
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};
use serde::Deserialize;

use crate::core::{
    GraphicsQuality,
    tiered_textures::{load_tier, on_disk, tier_name},
};
use crate::world::vegetation::wind::PlantFrame;

const SHADER: &str = "shaders/vegetation/impostor.wesl";
const PREPASS_SHADER: &str = "shaders/vegetation/impostor_prepass.wesl";
const INDEX_FILE: &str = "models/vegetation/impostors.ron";

/// The opacity below which a pixel of the card is cut away.
pub(super) const CUTOFF: f32 = 0.45;

/// What part of space a plant's views show, metres from its foot.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Extent {
    pub half_width: f32,
    pub bottom: f32,
    pub top: f32,
}

/// The baker's index: the plants that have an impostor, by file stem.
#[derive(Resource, Deserialize, Clone, Debug, Default)]
pub struct ImpostorIndex {
    pub views: usize,
    pub columns: usize,
    pub plants: HashMap<String, Extent>,
}

impl ImpostorIndex {
    /// Reads the index. Without it no plant has an impostor.
    pub fn load() -> ImpostorIndex {
        let path = on_disk(INDEX_FILE);
        let parsed = fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| ron::from_str::<ImpostorIndex>(&text).map_err(|e| e.to_string()));
        match parsed {
            Ok(index) if index.views > 0 && index.columns > 0 => index,
            Ok(_) => {
                warn!("plant impostors {}: no views", path.display());
                ImpostorIndex::default()
            }
            Err(err) => {
                warn!(
                    "no plant impostors ({}: {err}); far plants keep their meshes. Run \
                     `cargo run -p bake_impostors --release`, then compress_textures.",
                    path.display()
                );
                ImpostorIndex::default()
            }
        }
    }
}

/// Uniform block shared with `impostor.wesl`. Field order matters.
#[derive(ShaderType, Clone, Copy, Debug)]
pub struct ImpostorParams {
    /// rgb: linear multiplier on the albedo of leaves. w: the share of
    /// light that passes through a leaf.
    pub leaf_colour: Vec4,
    /// rgb: the same for bark.
    pub bark_colour: Vec4,
    /// x: half the width a view shows, y its lower and z its upper edge,
    /// metres. w: the opacity below which a pixel is cut away.
    pub extent: Vec4,
    /// x: views round the trunk. y, z: their columns and rows.
    pub grid: Vec4,
}

/// The views: albedo (sRGB), normal (BC5, in each view's own axes) and a
/// pack of R sky light, G leaf share, B opacity.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct ImpostorMaterial {
    #[uniform(0)]
    pub params: ImpostorParams,
    #[texture(1)]
    #[sampler(2)]
    pub albedo: Handle<Image>,
    #[texture(3)]
    pub normal: Handle<Image>,
    #[texture(4)]
    pub pack: Handle<Image>,
    /// The wind and the water, and the gust texture, as on the meshes.
    #[storage(5, read_only)]
    pub frame: Handle<ShaderBuffer>,
    #[texture(6)]
    #[sampler(7)]
    pub gusts: Handle<Image>,
}

impl Material for ImpostorMaterial {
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

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(CUTOFF)
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The same two attributes in every pass: corner and UV.
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
        ])?];
        // The card always faces the view; which way it winds does not
        // matter.
        descriptor.primitive.cull_mode = None;
        // Light through the leaves (Bevy's second diffuse lobe).
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment
                .shader_defs
                .push("STANDARD_MATERIAL_DIFFUSE_TRANSMISSION".into());
        }
        Ok(())
    }
}

/// The card: x from -1 to 1 across, y from 0 at the foot to 1 at the top.
/// The shader stands it up and sizes it.
pub fn card_mesh() -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ],
    )
    // A view's rows run down from its top edge.
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    )
    .with_inserted_indices(Indices::U16(vec![0, 1, 2, 0, 2, 3]))
}

pub(super) fn sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    }
}

/// The colours a plant's impostor is multiplied by, from its surfaces.
#[derive(Clone, Copy, Debug)]
pub struct ImpostorColours {
    pub leaf: Vec3,
    pub bark: Vec3,
    pub translucency: f32,
    /// The share of the leaves that are on the plant.
    pub density: f32,
}

/// The material of a plant's impostor, or none (with the missing file
/// named) if its textures are not there.
pub fn material(
    index: &ImpostorIndex,
    stem: &str,
    extent: Extent,
    colours: ImpostorColours,
    quality: GraphicsQuality,
    frame: &PlantFrame,
    asset_server: &AssetServer,
) -> Result<ImpostorMaterial, String> {
    // One view is a sixteenth of the texture, and a tree fills more of the
    // screen at the hand-over than its view has pixels in the lower sizes:
    // impostors take the largest size but on Low.
    let tier = tier_name(match quality {
        GraphicsQuality::Low => GraphicsQuality::High,
        _ => GraphicsQuality::Ultra,
    });
    let get = |map: &str, srgb: bool| {
        let prefix = format!("textures/vegetation/impostors/{stem}_{map}");
        load_tier(asset_server, &prefix, tier, srgb, sampler())
    };
    let rows = index.views.div_ceil(index.columns);
    Ok(ImpostorMaterial {
        params: ImpostorParams {
            leaf_colour: colours.leaf.extend(colours.translucency),
            bark_colour: colours.bark.extend(colours.density),
            extent: Vec4::new(extent.half_width, extent.bottom, extent.top, CUTOFF),
            grid: Vec4::new(index.views as f32, index.columns as f32, rows as f32, 0.0),
        },
        albedo: get("albedo", true)?,
        normal: get("normal", false)?,
        pack: get("pack", false)?,
        frame: frame.buffer.clone(),
        gusts: frame.gusts.clone(),
    })
}

pub(super) fn build(app: &mut App) {
    app.add_plugins(MaterialPlugin::<ImpostorMaterial>::default())
        .insert_resource(ImpostorIndex::load());
}
