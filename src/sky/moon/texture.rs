/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The lunar maps from the NASA CGI Moon Kit: LROC colour albedo (BC7) and
//! LOLA relief normals (BC5), per-tier KTX2 files produced by
//! `tools/compress_textures`, with procedural stand-ins when missing.

use bevy::{
    asset::{RenderAssetUsages, io::file::FileAssetReader},
    image::{
        ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler,
        ImageSamplerDescriptor,
    },
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin};

use super::photometry::MEAN_ALBEDO;
use crate::{
    core::GraphicsQuality,
    sky::celestial::background::{SkyMaterial, SkyMaterialHandle},
};

/// Equirectangular maps, longitude 0 at the centre, north up.
const ALBEDO_PREFIX: &str = "textures/sky/moon_albedo";
/// LOLA relief as tangent-space normals (R east, G north).
const NORMAL_PREFIX: &str = "textures/sky/moon_normal";
/// Procedural fallback size; the disc is only tens of pixels on screen.
const FALLBACK_WIDTH: u32 = 512;

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Update,
        select_texture.run_if(resource_changed::<GraphicsQuality>),
    );
}

fn tier_name(quality: GraphicsQuality) -> &'static str {
    match quality {
        GraphicsQuality::Low => "low",
        GraphicsQuality::Medium => "medium",
        GraphicsQuality::High => "high",
        GraphicsQuality::Ultra => "ultra",
    }
}

/// The procedural stand-ins, built on first use.
#[derive(Default)]
struct Fallbacks {
    albedo: Option<Handle<Image>>,
    normal: Option<Handle<Image>>,
}

/// Picks the tier's KTX2 files if they exist, procedural stand-ins otherwise.
fn select_texture(
    quality: Res<GraphicsQuality>,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    sky: Res<SkyMaterialHandle>,
    mut materials: ResMut<Assets<SkyMaterial>>,
    mut fallbacks: Local<Fallbacks>,
) {
    let tier = tier_name(*quality);
    let albedo = load_tier(&asset_server, ALBEDO_PREFIX, tier, true).unwrap_or_else(|path| {
        warn!(
            "moon albedo {path} not found; using a procedural moon. Fetch and compress \
             the NASA CGI Moon Kit (see assets/textures/CREDITS.md) for the real map."
        );
        fallbacks
            .albedo
            .get_or_insert_with(|| images.add(procedural_moon(FALLBACK_WIDTH)))
            .clone()
    });
    let normal = load_tier(&asset_server, NORMAL_PREFIX, tier, false).unwrap_or_else(|path| {
        warn!("moon normal map {path} not found; the moon is drawn without relief.");
        fallbacks
            .normal
            .get_or_insert_with(|| images.add(flat_normal()))
            .clone()
    });
    let Some(mut material) = materials.get_mut(&sky.0) else {
        return;
    };
    material.moon_albedo = Some(albedo);
    material.moon_normal = Some(normal);
}

/// Loads `<prefix>.<tier>.ktx2`, or returns its path on disk if it is missing.
/// Bevy takes the sRGB-ness of BC7 from the loader settings, not the file.
fn load_tier(
    asset_server: &AssetServer,
    prefix: &str,
    tier: &str,
    srgb: bool,
) -> Result<Handle<Image>, String> {
    let path = format!("{prefix}.{tier}.ktx2");
    let on_disk = FileAssetReader::get_base_path().join("assets").join(&path);
    if !on_disk.is_file() {
        return Err(on_disk.display().to_string());
    }
    info!("moon texture: {path}");
    Ok(asset_server
        .load_builder()
        .with_settings(move |settings: &mut ImageLoaderSettings| {
            settings.is_srgb = srgb;
            settings.sampler = ImageSampler::Descriptor(sampler());
        })
        .load(path))
}

/// A single texel pointing straight up (no relief).
fn flat_normal() -> Image {
    let mut image = Image::new(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![128, 128],
        TextureFormat::Rg8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(sampler());
    image
}

/// Longitude wraps; latitude clamps at the poles.
fn sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..default()
    }
}

/// A plausible stand-in: dark maria on bright highlands with fine detail,
/// sampled on the sphere so it has no seam, scaled to [`MEAN_ALBEDO`], with
/// a full box-filtered mip chain.
fn procedural_moon(width: u32) -> Image {
    let height = width / 2;
    let maria = Fbm::<Perlin>::new(17).set_octaves(3).set_frequency(1.3);
    let detail = Fbm::<Perlin>::new(29).set_octaves(6).set_frequency(9.0);
    let mut albedo = vec![0.0f32; (width * height) as usize];
    let (mut weighted, mut weight) = (0.0f64, 0.0f64);
    for y in 0..height {
        let latitude =
            std::f64::consts::FRAC_PI_2 - (y as f64 + 0.5) / height as f64 * std::f64::consts::PI;
        for x in 0..width {
            let longitude = ((x as f64 + 0.5) / width as f64 - 0.5) * std::f64::consts::TAU;
            let p = [
                latitude.cos() * longitude.cos(),
                latitude.cos() * longitude.sin(),
                latitude.sin(),
            ];
            let mare = smoothstep(0.05, 0.25, maria.get(p));
            let base = 0.16 + (0.07 - 0.16) * mare;
            let value = base * (1.0 + 0.18 * detail.get(p));
            albedo[(y * width + x) as usize] = value as f32;
            weighted += value * latitude.cos();
            weight += latitude.cos();
        }
    }
    let scale = (MEAN_ALBEDO / (weighted / weight)) as f32;
    for value in &mut albedo {
        *value *= scale;
    }

    // Mip chain, box-filtered in linear light, stored as sRGB.
    let mut data = Vec::new();
    let (mut w, mut h) = (width, height);
    let mut level = albedo;
    let mut levels = 0;
    loop {
        for &value in &level {
            let srgb = (linear_to_srgb(value) * 255.0 + 0.5) as u8;
            data.extend_from_slice(&[srgb, srgb, srgb, 255]);
        }
        levels += 1;
        if w == 1 && h == 1 {
            break;
        }
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![0.0f32; (nw * nh) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let mut sum = 0.0;
                let mut count = 0.0;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (sx, sy) = ((x * 2 + dx).min(w - 1), (y * 2 + dy).min(h - 1));
                    sum += level[(sy * w + sx) as usize];
                    count += 1.0;
                }
                next[(y * nw + x) as usize] = sum / count;
            }
        }
        (w, h, level) = (nw, nh, next);
    }

    let mut image = Image::new_uninit(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels;
    image.sampler = ImageSampler::Descriptor(sampler());
    image
}

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn linear_to_srgb(value: f32) -> f32 {
    let v = value.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procedural_moon_has_full_mip_chain() {
        let image = procedural_moon(64);
        assert_eq!(image.texture_descriptor.mip_level_count, 7);
        let texels: usize = (0..7)
            .map(|l| (64usize >> l).max(1) * (32usize >> l).max(1))
            .sum();
        assert_eq!(image.data.as_ref().map(Vec::len), Some(texels * 4));
    }
}
