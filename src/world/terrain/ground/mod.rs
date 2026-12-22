/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The ground under the grass: a PBR material blending turf, damp soil and
//! mud through the ground map, with anti-tiling and parallax relief.

mod map;
mod material;
mod puddles;
mod textures;

use bevy::prelude::*;

pub use map::{GroundCell, GroundMap};
pub use material::{GroundMaterial, GroundParams};
pub use puddles::PuddleMap;

use super::heightmap::Heightmap;
use crate::{
    core::TextureQuality,
    world::wind::{Wind, WindSystems},
};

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
    /// The level of the standing water, 0 (none) to 1: everything whose
    /// bed in the [`PuddleMap`] lies below it is under water.
    pub puddles: f32,
    /// How thickly rain falls on the water, 0 (none) to 1 (rings
    /// everywhere).
    pub rain: f32,
}

impl Default for SurfaceWater {
    /// Mid-October in Polesia the ground rarely dries.
    fn default() -> Self {
        Self {
            soak: 0.28,
            film: 0.0,
            puddles: 0.0,
            rain: 0.0,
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
            || (self.puddles - other.puddles).abs() > Self::STEP
            || (self.rain - other.rain).abs() > 5.0 * Self::STEP
            || (self.soak == 0.0) != (other.soak == 0.0)
            || (self.film == 0.0) != (other.film == 0.0)
            || (self.puddles == 0.0) != (other.puddles == 0.0)
            || (self.rain == 0.0) != (other.rain == 0.0)
    }

    fn gpu(&self) -> Vec4 {
        Vec4::new(
            self.soak.clamp(0.0, 1.0),
            self.film.clamp(0.0, 1.0),
            self.puddles.clamp(0.0, 1.0),
            self.rain.clamp(0.0, 1.0),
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
                update_params.after(WindSystems),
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
    let puddles = PuddleMap::generate(heightmap, &map, GROUND_SEED);
    let puddle_image = images.add(puddles.to_image());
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
            wind: Vec4::ZERO,
        },
        ground_map: map_image.clone(),
        puddle_map: puddle_image,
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
    commands.insert_resource(puddles);
    handle
}

fn fallbacks_set(
    index: usize,
    fallbacks: &mut textures::GroundFallbacks,
    images: &mut Assets<Image>,
) -> textures::SetTextures {
    fallbacks.get(index, images)
}

/// The wind as the water's ripples need it: its direction to about a
/// degree and its speed to 0.1 m/s, so the material is rewritten only when
/// it has changed enough to see.
fn ripple_wind(wind: &Wind) -> Vec4 {
    let angle = wind.mean_direction.y.atan2(wind.mean_direction.x);
    let angle = (angle * 60.0).round() / 60.0;
    let speed = (wind.speed * 10.0).round() / 10.0;
    Vec4::new(angle.cos(), angle.sin(), speed, 0.0)
}

fn update_params(
    water: Res<SurfaceWater>,
    wind: Res<Wind>,
    handle: Res<GroundMaterialHandle>,
    mut materials: ResMut<Assets<GroundMaterial>>,
) {
    let (water, wind) = (water.gpu(), ripple_wind(&wind));
    let changed = materials
        .get(&handle.0)
        .is_some_and(|material| material.params.water != water || material.params.wind != wind);
    if !changed {
        return;
    }
    if let Some(mut material) = materials.get_mut(&handle.0) {
        material.params.water = water;
        material.params.wind = wind;
    }
}
