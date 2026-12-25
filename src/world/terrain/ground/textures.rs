/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The ground's texture sets: three texture arrays per tier (albedo,
//! normal, packed), one layer a set, written by `tools/compress_textures`;
//! with procedural stand-ins when they are missing (the game warns and
//! carries on).

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{
        Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    },
};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

use super::material::{GroundMaterial, LAYERS};
use crate::core::{
    GraphicsQuality,
    tiered_textures::{load_tier, tier_name},
};

/// One PBR set of the ground: a layer of the arrays.
pub struct GroundSet {
    /// The scan's id at Poly Haven (`assets/textures/CREDITS.md`).
    #[expect(
        dead_code,
        reason = "names the layer; the arrays are built by this order"
    )]
    pub id: &'static str,
    /// World metres covered by one repeat (the scan's physical size).
    pub tile_metres: f32,
    /// Metres between height 0 and 1 of the set's height map.
    pub relief_metres: f32,
    /// Albedo soaked, against dry: water in the pores of a surface keeps
    /// light in it. Mud is wet to begin with.
    pub soaked_albedo: f32,
    /// How much of a film of water stands on it, 0 to 1.
    pub film: f32,
    /// Stand-in look: linear albedo, roughness, height noise frequency.
    pub fallback: Fallback,
}

pub struct Fallback {
    pub albedo: [f32; 3],
    pub roughness: f32,
    /// Feature size of the stand-in's relief, in texels.
    pub feature: f64,
    pub seed: u32,
}

/// The layers, in the order of the arrays (`assets/textures/compress.ron`,
/// jobs `ground_*`) and of the shader (`terrain/ground.wesl`, `LAYER_*`).
pub const SETS: [GroundSet; LAYERS] = [
    // 0. Turf: dead and living, under the grass. 2.51 m scan.
    GroundSet {
        id: "grass_ground",
        tile_metres: 2.51,
        relief_metres: 0.03,
        soaked_albedo: 0.64,
        film: 0.5,
        fallback: Fallback {
            albedo: [0.105, 0.092, 0.045],
            roughness: 0.85,
            feature: 6.0,
            seed: 31,
        },
    },
    // 1. Soil: dark and damp, thin cover and bare ground. 1.30 m scan.
    GroundSet {
        id: "brown_mud_02",
        tile_metres: 1.3,
        relief_metres: 0.025,
        soaked_albedo: 0.55,
        film: 1.0,
        fallback: Fallback {
            albedo: [0.06, 0.045, 0.03],
            roughness: 0.8,
            feature: 18.0,
            seed: 32,
        },
    },
    // 2. Mud: wet, in the hollows. 1.30 m scan.
    GroundSet {
        id: "brown_mud_03",
        tile_metres: 1.3,
        relief_metres: 0.04,
        soaked_albedo: 0.85,
        film: 1.0,
        fallback: Fallback {
            albedo: [0.045, 0.035, 0.024],
            roughness: 0.35,
            feature: 30.0,
            seed: 33,
        },
    },
    // 3. Asphalt of Plant Road and Bridge Street.
    GroundSet {
        id: "asphalt_02",
        tile_metres: 3.0,
        relief_metres: 0.006,
        soaked_albedo: 0.62,
        film: 1.0,
        fallback: Fallback {
            albedo: [0.05, 0.05, 0.052],
            roughness: 0.8,
            feature: 3.0,
            seed: 34,
        },
    },
    // 4. Asphalt of the town's side streets: older and paler.
    GroundSet {
        id: "asphalt_04",
        tile_metres: 4.0,
        relief_metres: 0.006,
        soaked_albedo: 0.6,
        film: 1.0,
        fallback: Fallback {
            albedo: [0.085, 0.083, 0.08],
            roughness: 0.85,
            feature: 3.0,
            seed: 35,
        },
    },
    // 5. Patched and broken stretches of asphalt.
    GroundSet {
        id: "tarred_gravel",
        tile_metres: 2.2,
        relief_metres: 0.01,
        soaked_albedo: 0.62,
        film: 1.0,
        fallback: Fallback {
            albedo: [0.06, 0.058, 0.055],
            roughness: 0.75,
            feature: 4.0,
            seed: 36,
        },
    },
    // 6. Gravel shoulders.
    GroundSet {
        id: "gravel_road",
        tile_metres: 2.0,
        relief_metres: 0.02,
        soaked_albedo: 0.68,
        film: 0.8,
        fallback: Fallback {
            albedo: [0.2, 0.185, 0.16],
            roughness: 0.9,
            feature: 5.0,
            seed: 37,
        },
    },
    // 7. Shoulder to verge, yards, sandbars.
    GroundSet {
        id: "gravelly_sand",
        tile_metres: 2.5,
        relief_metres: 0.015,
        soaked_albedo: 0.62,
        film: 0.7,
        fallback: Fallback {
            albedo: [0.24, 0.2, 0.15],
            roughness: 0.9,
            feature: 8.0,
            seed: 38,
        },
    },
    // 8. Dirt track, dry.
    GroundSet {
        id: "dry_mud_field_001",
        tile_metres: 3.0,
        relief_metres: 0.03,
        soaked_albedo: 0.55,
        film: 1.0,
        fallback: Fallback {
            albedo: [0.15, 0.12, 0.085],
            roughness: 0.85,
            feature: 14.0,
            seed: 39,
        },
    },
    // 9. Dirt track, wet stretches.
    GroundSet {
        id: "muddy_tracks",
        tile_metres: 2.25,
        relief_metres: 0.05,
        soaked_albedo: 0.85,
        film: 1.0,
        fallback: Fallback {
            albedo: [0.07, 0.055, 0.04],
            roughness: 0.45,
            feature: 24.0,
            seed: 40,
        },
    },
    // 10. The forest track and the pine forest's floor: pale sand, needles.
    GroundSet {
        id: "forrest_sand_01",
        tile_metres: 2.0,
        relief_metres: 0.02,
        soaked_albedo: 0.6,
        film: 0.6,
        fallback: Fallback {
            albedo: [0.2, 0.165, 0.115],
            roughness: 0.9,
            feature: 7.0,
            seed: 41,
        },
    },
    // 11. Footpaths.
    GroundSet {
        id: "forest_ground_06",
        tile_metres: 2.1,
        relief_metres: 0.03,
        soaked_albedo: 0.6,
        film: 0.7,
        fallback: Fallback {
            albedo: [0.085, 0.07, 0.05],
            roughness: 0.85,
            feature: 10.0,
            seed: 42,
        },
    },
    // 12. The mixed forest's floor.
    GroundSet {
        id: "forest_floor",
        tile_metres: 2.1,
        relief_metres: 0.03,
        soaked_albedo: 0.62,
        film: 0.5,
        fallback: Fallback {
            albedo: [0.08, 0.065, 0.04],
            roughness: 0.9,
            feature: 9.0,
            seed: 43,
        },
    },
    // 13. The mixed forest's floor, deep litter.
    GroundSet {
        id: "dry_decay_leaves",
        tile_metres: 2.0,
        relief_metres: 0.03,
        soaked_albedo: 0.6,
        film: 0.5,
        fallback: Fallback {
            albedo: [0.13, 0.085, 0.045],
            roughness: 0.85,
            feature: 12.0,
            seed: 44,
        },
    },
    // 14. Fields.
    GroundSet {
        id: "farm_soil",
        tile_metres: 2.0,
        relief_metres: 0.04,
        soaked_albedo: 0.55,
        film: 0.9,
        fallback: Fallback {
            albedo: [0.09, 0.07, 0.05],
            roughness: 0.85,
            feature: 16.0,
            seed: 45,
        },
    },
    // 15. Market Square (laid by B6).
    GroundSet {
        id: "cobblestone_pavement",
        tile_metres: 2.5,
        relief_metres: 0.02,
        soaked_albedo: 0.65,
        film: 1.0,
        fallback: Fallback {
            albedo: [0.11, 0.105, 0.1],
            roughness: 0.7,
            feature: 20.0,
            seed: 46,
        },
    },
];

/// File prefix of the arrays under `assets/`.
const PREFIX: &str = "textures/ground/ground";

/// Edge of the procedural stand-ins, texels.
const FALLBACK_SIZE: u32 = 256;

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

/// The three arrays.
#[derive(Clone)]
pub struct SetTextures {
    pub albedo: Handle<Image>,
    pub normal: Handle<Image>,
    pub pack: Handle<Image>,
}

/// Stand-ins, built once on first use.
#[derive(Resource, Default)]
pub struct GroundFallbacks {
    arrays: Option<SetTextures>,
}

impl GroundFallbacks {
    pub fn get(&mut self, images: &mut Assets<Image>) -> SetTextures {
        self.arrays
            .get_or_insert_with(|| procedural_arrays(images))
            .clone()
    }
}

/// Loads the tier's arrays. They are used together or not at all: with
/// any of the three missing the ground is drawn with the stand-ins, and
/// the missing files are named in a warning.
pub fn load_arrays(
    quality: GraphicsQuality,
    asset_server: &AssetServer,
    images: &mut Assets<Image>,
    fallbacks: &mut GroundFallbacks,
) -> SetTextures {
    let tier = tier_name(quality);
    let load = |suffix: &str, srgb: bool| {
        let prefix = format!("{PREFIX}_{suffix}");
        load_tier(asset_server, &prefix, tier, srgb, surface_sampler())
    };
    match (
        load("albedo", true),
        load("normal", false),
        load("pack", false),
    ) {
        (Ok(albedo), Ok(normal), Ok(pack)) => SetTextures {
            albedo,
            normal,
            pack,
        },
        (albedo, normal, pack) => {
            let missing: Vec<String> = [albedo, normal, pack]
                .into_iter()
                .filter_map(Result::err)
                .collect();
            warn!(
                "ground textures missing ({}); using procedural stand-ins. Run fetch_textures and \
                 compress_textures (see assets/textures/CREDITS.md) for the real ground.",
                missing.join(", ")
            );
            fallbacks.get(images)
        }
    }
}

/// Puts the arrays into the material.
pub fn assign(material: &mut GroundMaterial, textures: SetTextures) {
    material.albedo = textures.albedo;
    material.normal = textures.normal;
    material.pack = textures.pack;
}

/// Reloads the arrays when the quality tier changes.
pub(super) fn select_textures(
    quality: Res<crate::core::TextureQuality>,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut fallbacks: ResMut<GroundFallbacks>,
    handle: Res<super::GroundMaterialHandle>,
    mut materials: ResMut<Assets<GroundMaterial>>,
) {
    let textures = load_arrays(quality.0, &asset_server, &mut images, &mut fallbacks);
    if let Some(mut material) = materials.get_mut(&handle.0) {
        assign(&mut material, textures);
    }
}

/// The three maps of one tileable stand-in set, each with its mip chain:
/// noise relief, albedo following it, normals from its slopes.
fn procedural_set(fallback: &Fallback) -> [Vec<u8>; 3] {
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
    [albedo, normal, pack].map(|data| with_mips(data, size))
}

/// An array of `LAYERS` square RGBA8 layers of `size` texels, each layer
/// followed by its mip chain (the order `Image` expects).
fn array_image(data: Vec<u8>, size: u32, format: TextureFormat) -> Image {
    // `Image::new` takes one level only; the chains follow level 0.
    let mut image = Image::new_uninit(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: LAYERS as u32,
        },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = size.ilog2() + 1;
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    image.sampler = ImageSampler::Descriptor(surface_sampler());
    image
}

/// Stand-in arrays: every set's procedural maps, a layer each.
fn procedural_arrays(images: &mut Assets<Image>) -> SetTextures {
    let mut data: [Vec<u8>; 3] = default();
    for set in &SETS {
        for (all, layer) in data.iter_mut().zip(procedural_set(&set.fallback)) {
            all.extend(layer);
        }
    }
    let [albedo, normal, pack] = data;
    let mut make = |data, format| images.add(array_image(data, FALLBACK_SIZE, format));
    SetTextures {
        albedo: make(albedo, TextureFormat::Rgba8UnormSrgb),
        normal: make(normal, TextureFormat::Rgba8Unorm),
        pack: make(pack, TextureFormat::Rgba8Unorm),
    }
}

/// One-texel arrays for the material to be made with, before the tier's
/// files (or the stand-ins) are picked: mid grey, flat, rough.
pub fn placeholder_arrays(images: &mut Assets<Image>) -> SetTextures {
    let mut make =
        |texel: [u8; 4], format| images.add(array_image(texel.repeat(LAYERS), 1, format));
    SetTextures {
        albedo: make([90, 85, 70, 255], TextureFormat::Rgba8UnormSrgb),
        normal: make([128, 128, 0, 255], TextureFormat::Rgba8Unorm),
        pack: make([220, 255, 128, 255], TextureFormat::Rgba8Unorm),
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
