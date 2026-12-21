/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The ground material: three PBR sets blended through the ground map, lit by
//! Bevy's PBR functions (see `assets/shaders/terrain/ground.wesl`).

use bevy::{
    pbr::{Material, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};

const SHADER: &str = "shaders/terrain/ground.wesl";
const PREPASS_SHADER: &str = "shaders/terrain/ground_prepass.wesl";

/// Uniform block shared with `ground.wesl`. Field order matters.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct GroundParams {
    /// World metres covered by one repeat of the turf, soil and mud sets
    /// (the scans' physical size). `w` is unused.
    pub tile_metres: Vec4,
    /// Relief of each set: metres between height 0 and 1 of its height map.
    pub relief_metres: Vec4,
    /// World XZ of the ground map's (0, 0) corner.
    pub map_origin: Vec2,
    /// One over the ground map's edge length, 1/m.
    pub map_inv_size: f32,
    /// Distance in metres beyond which parallax is off.
    pub parallax_distance: f32,
    /// Grass canopy match: distance where the grass starts to thin, and
    /// where it has faded out completely (metres). The ground under the
    /// grass moves towards the canopy colour in between.
    pub grass_fade_start: f32,
    pub grass_fade_end: f32,
    /// The water on the surface (`SurfaceWater`): x the soak, 0 (dry) to 1
    /// (soaked), which darkens porous ground; y the film on top, which
    /// makes it shine; z the level of the standing water; w how thickly
    /// rain falls on it.
    pub water: Vec4,
    /// The wind over the water: xy the unit direction it blows towards,
    /// z its mean speed, m/s.
    pub wind: Vec4,
}

/// The ground's textures, per set: albedo (sRGB), normal (BC5, X and Y) and
/// a packed map (R roughness, G ambient occlusion, B height).
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct GroundMaterial {
    #[uniform(0)]
    pub params: GroundParams,
    /// See `ground::map` for the channels.
    #[texture(1)]
    #[sampler(2)]
    pub ground_map: Handle<Image>,
    /// Every surface texture shares this sampler (repeat, anisotropic).
    #[texture(3)]
    #[sampler(4)]
    pub turf_albedo: Handle<Image>,
    #[texture(5)]
    pub turf_normal: Handle<Image>,
    #[texture(6)]
    pub turf_pack: Handle<Image>,
    #[texture(7)]
    pub soil_albedo: Handle<Image>,
    #[texture(8)]
    pub soil_normal: Handle<Image>,
    #[texture(9)]
    pub soil_pack: Handle<Image>,
    #[texture(10)]
    pub mud_albedo: Handle<Image>,
    #[texture(11)]
    pub mud_normal: Handle<Image>,
    #[texture(12)]
    pub mud_pack: Handle<Image>,
    /// See `ground::puddles`: the bed of the standing water.
    #[texture(13)]
    pub puddle_map: Handle<Image>,
}

impl Material for GroundMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }
}

pub(super) fn build(app: &mut App) {
    app.add_plugins(MaterialPlugin::<GroundMaterial>::default());
}
