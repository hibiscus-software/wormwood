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
use crate::core::GraphicsQuality;

/// Seed of the ground map (coverage, wetness, paths, dead share).
pub const GROUND_SEED: u32 = 0x5e7;

/// How damp the surface is, 0 (dry) to 1 (soaked). Mid-October in Polesia
/// the ground rarely dries; stage 04 weather drives this.
#[derive(Resource, Clone, Copy, Debug)]
pub struct Dampness(pub f32);

impl Default for Dampness {
    fn default() -> Self {
        Self(0.35)
    }
}

/// The one ground material, shared by every terrain chunk.
#[derive(Resource, Clone, Debug)]
pub struct GroundMaterialHandle(pub Handle<GroundMaterial>);

/// The ground map texture, also bound by the grass.
#[expect(dead_code, reason = "read by the grass placement")]
#[derive(Resource, Clone, Debug)]
pub struct GroundMapImage(pub Handle<Image>);

pub(super) fn build(app: &mut App) {
    material::build(app);
    app.init_resource::<Dampness>()
        .init_resource::<textures::GroundFallbacks>()
        .add_systems(
            Update,
            (
                textures::select_textures.run_if(resource_changed::<GraphicsQuality>),
                update_params.run_if(resource_changed::<Dampness>),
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
            dampness: Dampness::default().0,
            parallax_distance: 15.0,
            grass_fade_start: 1.0e6,
            grass_fade_end: 2.0e6,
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
    dampness: Res<Dampness>,
    handle: Res<GroundMaterialHandle>,
    mut materials: ResMut<Assets<GroundMaterial>>,
) {
    if let Some(mut material) = materials.get_mut(&handle.0) {
        material.params.dampness = dampness.0.clamp(0.0, 1.0);
    }
}
