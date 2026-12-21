/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The ground's texture sets: per-tier KTX2 files from
//! `tools/compress_textures`, with procedural stand-ins when they are
//! missing (the game warns and carries on).

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

use super::material::GroundMaterial;
use crate::core::{
    GraphicsQuality,
    tiered_textures::{load_tier, tier_name},
};

/// One PBR set of the ground.
pub struct GroundSet {
    /// File prefix under `assets/`, e.g. `textures/ground/ground_turf`.
    pub prefix: &'static str,
    /// World metres covered by one repeat (the scan's physical size).
    pub tile_metres: f32,
    /// Metres between height 0 and 1 of the set's height map.
    pub relief_metres: f32,
    /// Stand-in look: linear albedo, roughness, height noise frequency.
    pub fallback: Fallback,
}

pub struct Fallback {
    pub albedo: [f32; 3],
    pub roughness: f32,
    /// Feature size of the stand-in's relief, in texels of 512.
    pub feature: f64,
    pub seed: u32,
}

/// Turf, soil, mud: the order of the shader's sets.
pub const SETS: [GroundSet; 3] = [
    // Poly Haven grass_ground: 2.51 m square scan.
    GroundSet {
        prefix: "textures/ground/ground_turf",
        tile_metres: 2.51,
        relief_metres: 0.03,
        fallback: Fallback {
            albedo: [0.105, 0.092, 0.045],
            roughness: 0.85,
            feature: 6.0,
            seed: 31,
        },
    },
    // Poly Haven brown_mud_02: 1.30 m square scan.
    GroundSet {
        prefix: "textures/ground/ground_soil",
        tile_metres: 1.30,
        relief_metres: 0.025,
        fallback: Fallback {
            albedo: [0.06, 0.045, 0.03],
            roughness: 0.8,
            feature: 18.0,
            seed: 32,
        },
    },
    // Poly Haven brown_mud_03: 1.30 m square scan.
    GroundSet {
        prefix: "textures/ground/ground_mud",
        tile_metres: 1.30,
        relief_metres: 0.04,
        fallback: Fallback {
            albedo: [0.045, 0.035, 0.024],
            roughness: 0.35,
            feature: 30.0,
            seed: 33,
        },
    },
];

/// Edge of the procedural stand-ins, texels.
const FALLBACK_SIZE: u32 = 512;

/// Repeat, trilinear, 16× anisotropic: ground is seen at grazing angles.
pub fn surface_sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..default()
    }
}

/// The three maps of one set.
#[derive(Clone)]
pub struct SetTextures {
    pub albedo: Handle<Image>,
    pub normal: Handle<Image>,
    pub pack: Handle<Image>,
}

/// Stand-ins, built once on first use.
#[derive(Resource, Default)]
pub struct GroundFallbacks {
    sets: [Option<SetTextures>; 3],
}

impl GroundFallbacks {
    pub fn get(&mut self, index: usize, images: &mut Assets<Image>) -> SetTextures {
        self.sets[index]
            .get_or_insert_with(|| procedural_set(&SETS[index].fallback, images))
            .clone()
    }
}

/// Loads a set's tier, map by map; any missing map is replaced by the
/// set's stand-in and named in a warning.
pub fn load_set(
    index: usize,
    quality: GraphicsQuality,
    asset_server: &AssetServer,
    images: &mut Assets<Image>,
    fallbacks: &mut GroundFallbacks,
) -> SetTextures {
    let set = &SETS[index];
    let tier = tier_name(quality);
    let mut missing = Vec::new();
    let mut load = |suffix: &str, srgb: bool| {
        let prefix = format!("{}_{suffix}", set.prefix);
        load_tier(asset_server, &prefix, tier, srgb, surface_sampler())
            .map_err(|path| missing.push(path))
            .ok()
    };
    let albedo = load("albedo", true);
    let normal = load("normal", false);
    let pack = load("pack", false);
    if !missing.is_empty() {
        warn!(
            "ground textures missing ({}); using procedural stand-ins. Run fetch_textures and \
             compress_textures (see assets/textures/CREDITS.md) for the real ground.",
            missing.join(", ")
        );
    }
    let mut stand_in = None;
    let mut or_stand_in = |handle: Option<Handle<Image>>,
                           pick: fn(SetTextures) -> Handle<Image>| {
        handle.unwrap_or_else(|| {
            pick(
                stand_in
                    .get_or_insert_with(|| fallbacks.get(index, images))
                    .clone(),
            )
        })
    };
    SetTextures {
        albedo: or_stand_in(albedo, |s| s.albedo),
        normal: or_stand_in(normal, |s| s.normal),
        pack: or_stand_in(pack, |s| s.pack),
    }
}

/// Puts a set's maps into the material.
pub fn assign(material: &mut GroundMaterial, index: usize, textures: SetTextures) {
    let SetTextures {
        albedo,
        normal,
        pack,
    } = textures;
    match index {
        0 => {
            material.turf_albedo = albedo;
            material.turf_normal = normal;
            material.turf_pack = pack;
        }
        1 => {
            material.soil_albedo = albedo;
            material.soil_normal = normal;
            material.soil_pack = pack;
        }
        _ => {
            material.mud_albedo = albedo;
            material.mud_normal = normal;
            material.mud_pack = pack;
        }
    }
}

/// Reloads every set when the quality tier changes.
pub(super) fn select_textures(
    quality: Res<crate::core::TextureQuality>,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut fallbacks: ResMut<GroundFallbacks>,
    handle: Res<super::GroundMaterialHandle>,
    mut materials: ResMut<Assets<GroundMaterial>>,
) {
    let sets: Vec<SetTextures> = (0..SETS.len())
        .map(|index| load_set(index, quality.0, &asset_server, &mut images, &mut fallbacks))
        .collect();
    let Some(mut material) = materials.get_mut(&handle.0) else {
        return;
    };
    for (index, textures) in sets.into_iter().enumerate() {
        assign(&mut material, index, textures);
    }
}

/// A tileable stand-in set: noise relief, albedo following it, normals from
/// its slopes.
fn procedural_set(fallback: &Fallback, images: &mut Assets<Image>) -> SetTextures {
    let size = FALLBACK_SIZE as usize;
    let height = tileable_noise(size, fallback.feature, fallback.seed);
    let mut albedo = Vec::with_capacity(size * size * 4);
    let mut normal = Vec::with_capacity(size * size * 4);
    let mut pack = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let h = height[y * size + x];
            let shade = 0.75 + 0.5 * h;
            for c in fallback.albedo {
                albedo.push(srgb8(c * shade));
            }
            albedo.push(255);
            // Slope in height units per texel; the stand-in relief is mild.
            let at = |dx: isize, dy: isize| {
                let xx = (x as isize + dx).rem_euclid(size as isize) as usize;
                let yy = (y as isize + dy).rem_euclid(size as isize) as usize;
                height[yy * size + xx]
            };
            let sx = (at(1, 0) - at(-1, 0)) * 4.0;
            let sy = (at(0, -1) - at(0, 1)) * 4.0;
            let n = Vec3::new(-sx, -sy, 1.0).normalize();
            normal.extend_from_slice(&[unorm8(0.5 + 0.5 * n.x), unorm8(0.5 + 0.5 * n.y), 0, 255]);
            pack.extend_from_slice(&[
                unorm8(fallback.roughness),
                unorm8(0.7 + 0.3 * h),
                unorm8(h),
                255,
            ]);
        }
    }
    let mut make = |data: Vec<u8>, format: TextureFormat| {
        // `Image::new` takes one level only; the chain follows level 0.
        let mut image = Image::new_uninit(
            Extent3d {
                width: FALLBACK_SIZE,
                height: FALLBACK_SIZE,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            format,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.data = Some(with_mips(data, size));
        image.texture_descriptor.mip_level_count = FALLBACK_SIZE.ilog2() + 1;
        image.sampler = ImageSampler::Descriptor(surface_sampler());
        images.add(image)
    };
    SetTextures {
        albedo: make(albedo, TextureFormat::Rgba8UnormSrgb),
        normal: make(normal, TextureFormat::Rgba8Unorm),
        pack: make(pack, TextureFormat::Rgba8Unorm),
    }
}

/// Noise in [0, 1] that tiles over `size` texels: four offset copies of the
/// noise cross-faded so opposite edges match.
fn tileable_noise(size: usize, feature: f64, seed: u32) -> Vec<f32> {
    let fbm = Fbm::<Perlin>::new(seed)
        .set_octaves(5)
        .set_frequency(1.0 / feature)
        .set_persistence(0.55);
    let n = size as f64;
    let mut out = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let (u, v) = (x as f64 / n, y as f64 / n);
            let (px, py) = (x as f64, y as f64);
            let value = fbm.get([px, py]) * (1.0 - u) * (1.0 - v)
                + fbm.get([px - n, py]) * u * (1.0 - v)
                + fbm.get([px, py - n]) * (1.0 - u) * v
                + fbm.get([px - n, py - n]) * u * v;
            out.push((0.5 + 0.9 * value as f32).clamp(0.0, 1.0));
        }
    }
    out
}

/// Appends a 2×2 box-filtered mip chain to square RGBA8 data. (sRGB data is
/// averaged in encoded space: fine for a stand-in.)
fn with_mips(mut data: Vec<u8>, size: usize) -> Vec<u8> {
    let mut level = data.clone();
    let mut side = size;
    while side > 1 {
        let half = side / 2;
        let mut next = Vec::with_capacity(half * half * 4);
        for y in 0..half {
            for x in 0..half {
                for c in 0..4 {
                    let at = |xx: usize, yy: usize| u32::from(level[(yy * side + xx) * 4 + c]);
                    let sum = at(2 * x, 2 * y)
                        + at(2 * x + 1, 2 * y)
                        + at(2 * x, 2 * y + 1)
                        + at(2 * x + 1, 2 * y + 1);
                    next.push(((sum + 2) / 4) as u8);
                }
            }
        }
        data.extend_from_slice(&next);
        level = next;
        side = half;
    }
    data
}

fn unorm8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn srgb8(linear: f32) -> u8 {
    let l = linear.clamp(0.0, 1.0);
    let encoded = if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    unorm8(encoded)
}
