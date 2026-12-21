/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The ground under the grass: a PBR material blending turf, damp soil and
//! mud through the ground map, with anti-tiling and parallax relief.

mod map;
mod material;
mod textures;

use bevy::prelude::*;

pub use map::GroundMap;
pub use material::{GroundMaterial, GroundParams};

use super::heightmap::Heightmap;
use crate::core::TextureQuality;

/// Seed of the ground map (coverage, wetness, paths, dead share).
pub const GROUND_SEED: u32 = 0x5e7;

/// The water on the surfaces, written by `weather::wetness`: what the
/// ground and the grass shade with. Shares, 0 to 1.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SurfaceWater {
    /// Water in the top of the ground, 0 (dry) to 1 (soaked): darkens it.
    pub soak: f32,
    /// The film of water on top of things, 0 (none) to 1: makes them
    /// shine, and weighs the blades down.
    pub film: f32,
}

impl Default for SurfaceWater {
    /// Mid-October in Polesia the ground rarely dries.
    fn default() -> Self {
        Self {
            soak: 0.28,
            film: 0.0,
        }
    }
}

impl SurfaceWater {
    /// Steps smaller than this are not worth new material uniforms.
    const STEP: f32 = 0.002;

    /// Whether `other` looks different.
    pub fn differs(&self, other: &Self) -> bool {
        (self.soak - other.soak).abs() > Self::STEP
            || (self.film - other.film).abs() > Self::STEP
            || (self.soak == 0.0) != (other.soak == 0.0)
            || (self.film == 0.0) != (other.film == 0.0)
    }

    fn gpu(&self) -> Vec4 {
        Vec4::new(
            self.soak.clamp(0.0, 1.0),
            self.film.clamp(0.0, 1.0),
            0.0,
            0.0,
        )
    }
}

/// The one ground material, shared by every terrain chunk.
#[derive(Resource, Clone, Debug)]
pub struct GroundMaterialHandle(pub Handle<GroundMaterial>);

/// The ground map texture, also bound by the grass.
#[derive(Resource, Clone, Debug)]
pub struct GroundMapImage(pub Handle<Image>);

pub(super) fn build(app: &mut App) {
    material::build(app);
    app.init_resource::<SurfaceWater>()
        .init_resource::<textures::GroundFallbacks>()
        .add_systems(
            Update,
            (
                textures::select_textures.run_if(resource_changed::<TextureQuality>),
                update_params.run_if(resource_changed::<SurfaceWater>),
            )
                .run_if(resource_exists::<GroundMaterialHandle>),
        );
}

/// Generates the ground map from the heightmap and creates the material
/// (with stand-in textures; the tier's files are picked up right after).
pub(super) fn create(
    heightmap: &Heightmap,
    commands: &mut Commands,
    images: &mut Assets<Image>,
    materials: &mut Assets<GroundMaterial>,
) -> Handle<GroundMaterial> {
    let map = GroundMap::generate(heightmap, GROUND_SEED);
    let map_image = images.add(map.to_image());
    let mut fallbacks = textures::GroundFallbacks::default();
    let [turf, soil, mud] =
        std::array::from_fn(|index| fallbacks_set(index, &mut fallbacks, images));
    let sets = &textures::SETS;
    let material = GroundMaterial {
        params: GroundParams {
            tile_metres: Vec4::new(
                sets[0].tile_metres,
                sets[1].tile_metres,
                sets[2].tile_metres,
                1.0,
            ),
            relief_metres: Vec4::new(
                sets[0].relief_metres,
                sets[1].relief_metres,
                sets[2].relief_metres,
                0.0,
            ),
            map_origin: map.origin(),
            map_inv_size: 1.0 / map.size(),
            parallax_distance: 15.0,
            grass_fade_start: 1.0e6,
            grass_fade_end: 2.0e6,
            water: SurfaceWater::default().gpu(),
        },
        ground_map: map_image.clone(),
        turf_albedo: turf.albedo,
        turf_normal: turf.normal,
        turf_pack: turf.pack,
        soil_albedo: soil.albedo,
        soil_normal: soil.normal,
        soil_pack: soil.pack,
        mud_albedo: mud.albedo,
        mud_normal: mud.normal,
        mud_pack: mud.pack,
    };
    let handle = materials.add(material);
    commands.insert_resource(fallbacks);
    commands.insert_resource(GroundMaterialHandle(handle.clone()));
    commands.insert_resource(GroundMapImage(map_image));
    commands.insert_resource(map);
    handle
}

fn fallbacks_set(
    index: usize,
    fallbacks: &mut textures::GroundFallbacks,
    images: &mut Assets<Image>,
) -> textures::SetTextures {
    fallbacks.get(index, images)
}

fn update_params(
    water: Res<SurfaceWater>,
    handle: Res<GroundMaterialHandle>,
    mut materials: ResMut<Assets<GroundMaterial>>,
) {
    if let Some(mut material) = materials.get_mut(&handle.0) {
        material.params.water = water.gpu();
    }
}
