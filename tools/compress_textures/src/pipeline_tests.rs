/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! End-to-end: synthetic image -> mip chain -> BCn -> KTX2, read back with
//! the `ktx2` crate and with Bevy 0.20's own KTX2 loader.

use bevy_asset::RenderAssetUsages;
use bevy_image::{CompressedImageFormats, Image, ImageSampler, ImageType};
use wgpu_types::{TextureDataOrder, TextureDimension, TextureFormat, TextureViewDimension};

use crate::{
    encode, filter,
    filter::LinearImage,
    format::Format,
    ktx_file,
    normal::{self, NormalMap},
};

fn test_image(width: usize, height: usize, scale: f32) -> LinearImage {
    let mut data = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            let u = x as f32 / width as f32;
            let v = y as f32 / height as f32;
            data.extend_from_slice(&[u * scale, v * scale, 0.5 * scale]);
        }
    }
    LinearImage {
        width,
        height,
        channels: 3,
        data,
    }
}

fn build(format: Format, image: LinearImage) -> (Vec<u8>, Vec<Vec<u8>>) {
    let (w, h) = (image.width, image.height);
    let levels: Vec<Vec<u8>> = filter::mip_chain(image)
        .iter()
        .map(|level| encode::encode(level, format))
        .collect();
    let refs: Vec<&[u8]> = levels.iter().map(Vec::as_slice).collect();
    let mut file = Vec::new();
    ktx_file::write(&mut file, format, w, h, 0, &refs).unwrap();
    (file, levels)
}

fn check(format: Format, scale: f32, expected_vk: ktx2::Format, expected_wgpu: TextureFormat) {
    let (width, height) = (128, 64);
    let (file, levels) = build(format, test_image(width, height, scale));
    assert_eq!(levels.len(), 8);

    let reader = ktx2::Reader::new(file.as_slice()).unwrap();
    let header = reader.header();
    assert_eq!(header.format, Some(expected_vk));
    assert_eq!((header.pixel_width, header.pixel_height), (128, 64));
    assert_eq!(header.level_count, 8);
    for (level, (parsed, original)) in reader.levels().zip(&levels).enumerate() {
        let (w, h) = filter::mip_size(width, height, level);
        assert_eq!(parsed.data.len(), format.level_bytes(w, h), "level {level}");
        assert_eq!(parsed.data, original.as_slice());
    }

    // Bevy's loader. Its BC7 sRGB-vs-UNORM choice follows `is_srgb` (the
    // image loader's default is true), not the vkFormat.
    let image = Image::from_buffer(
        &file,
        ImageType::Extension("ktx2"),
        CompressedImageFormats::BC,
        true,
        ImageSampler::Default,
        RenderAssetUsages::default(),
    )
    .unwrap();
    let descriptor = &image.texture_descriptor;
    assert_eq!(descriptor.format, expected_wgpu);
    assert_eq!((descriptor.size.width, descriptor.size.height), (128, 64));
    assert_eq!(descriptor.size.depth_or_array_layers, 1);
    assert_eq!(descriptor.mip_level_count, 8);
    assert_eq!(descriptor.dimension, TextureDimension::D2);
    assert!(image.texture_view_descriptor.is_none());
    let total: usize = levels.iter().map(Vec::len).sum();
    assert_eq!(image.data.as_ref().map(Vec::len), Some(total));
}

/// A texture array: every level holds its layers one after another, and
/// Bevy reads it as a `D2Array` with the layers intact.
#[test]
fn an_array_loads_in_bevy_with_its_layers() {
    let (size, layers) = (16, 3);
    let format = Format::Bc7Unorm;
    // Each layer a flat grey of its own, so a mixed-up order would show.
    let chains: Vec<Vec<Vec<u8>>> = (0..layers)
        .map(|layer| {
            let grey = 0.2 + 0.3 * layer as f32;
            let image = LinearImage {
                width: size,
                height: size,
                channels: 3,
                data: vec![grey; size * size * 3],
            };
            filter::mip_chain(image)
                .iter()
                .map(|level| encode::encode(level, format))
                .collect()
        })
        .collect();
    let levels = crate::stack_layers(&chains, 0);
    let refs: Vec<&[u8]> = levels.iter().map(Vec::as_slice).collect();
    let mut file = Vec::new();
    ktx_file::write(&mut file, format, size, size, layers, &refs).unwrap();

    let reader = ktx2::Reader::new(file.as_slice()).unwrap();
    assert_eq!(reader.header().layer_count, layers as u32);
    assert_eq!(reader.header().level_count, 5);

    let image = Image::from_buffer(
        &file,
        ImageType::Extension("ktx2"),
        CompressedImageFormats::BC,
        false,
        ImageSampler::Default,
        RenderAssetUsages::default(),
    )
    .unwrap();
    let descriptor = &image.texture_descriptor;
    assert_eq!(descriptor.size.depth_or_array_layers, layers as u32);
    assert_eq!(descriptor.mip_level_count, 5);
    assert_eq!(image.data_order, TextureDataOrder::MipMajor);
    let view = image.texture_view_descriptor.as_ref().unwrap();
    assert_eq!(view.dimension, Some(TextureViewDimension::D2Array));
    // Level 0 of layer 1 follows level 0 of layer 0.
    let data = image.data.as_ref().unwrap();
    let block = format.level_bytes(size, size);
    assert_eq!(data[..block], chains[0][0][..]);
    assert_eq!(data[block..2 * block], chains[1][0][..]);
    assert_eq!(data[2 * block..3 * block], chains[2][0][..]);
}

#[test]
fn bc7_srgb_ktx2_loads_in_bevy() {
    check(
        Format::Bc7Srgb,
        1.0,
        ktx2::Format::BC7_SRGB_BLOCK,
        TextureFormat::Bc7RgbaUnormSrgb,
    );
}

#[test]
fn bc6h_ktx2_loads_in_bevy() {
    check(
        Format::Bc6hUfloat,
        500.0,
        ktx2::Format::BC6H_UFLOAT_BLOCK,
        TextureFormat::Bc6hRgbUfloat,
    );
}

#[test]
fn bc7_unorm_ktx2_loads_as_linear_in_bevy() {
    let (file, _) = build(Format::Bc7Unorm, test_image(16, 16, 1.0));
    let reader = ktx2::Reader::new(file.as_slice()).unwrap();
    assert_eq!(reader.header().format, Some(ktx2::Format::BC7_UNORM_BLOCK));
    assert_eq!(
        reader.transfer_function(),
        Some(ktx2::TransferFunction::Linear)
    );
    // The game loads packed maps with `is_srgb: false`.
    let image = Image::from_buffer(
        &file,
        ImageType::Extension("ktx2"),
        CompressedImageFormats::BC,
        false,
        ImageSampler::Default,
        RenderAssetUsages::default(),
    )
    .unwrap();
    assert_eq!(image.texture_descriptor.format, TextureFormat::Bc7RgbaUnorm);
}

#[test]
fn bevy_rejects_bc_when_gpu_lacks_it() {
    let (file, _) = build(Format::Bc7Srgb, test_image(8, 8, 1.0));
    let result = Image::from_buffer(
        &file,
        ImageType::Extension("ktx2"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Default,
        RenderAssetUsages::default(),
    );
    assert!(result.is_err());
}

#[test]
fn bc5_normal_map_from_height_loads_in_bevy() {
    // Gaussian bump on the equator, heights in km (tall, so the
    // slope is clear at 85 km per texel).
    let (width, height) = (128usize, 64usize);
    let mut data = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let dx = x as f32 - 64.0;
            let dy = y as f32 - 32.0;
            data.push(300.0 * (-(dx * dx + dy * dy) / 50.0).exp());
        }
    }
    let heights = LinearImage {
        width,
        height,
        channels: 1,
        data,
    };
    let params = NormalMap {
        radius: 1737.4,
        height_scale: 1.0,
    };
    // Height chain first, normals per level from that level's height.
    let chain = filter::mip_chain(heights);
    let normals: Vec<LinearImage> = chain
        .iter()
        .map(|h| normal::from_height(h, params))
        .collect();
    assert!(
        normals[0].data[(32 * width + 70) * 2] > 0.55,
        "east of the bump tilts east"
    );
    let levels: Vec<Vec<u8>> = normals
        .iter()
        .map(|n| encode::encode(n, Format::Bc5Unorm))
        .collect();
    let refs: Vec<&[u8]> = levels.iter().map(Vec::as_slice).collect();
    let mut file = Vec::new();
    ktx_file::write(&mut file, Format::Bc5Unorm, width, height, 0, &refs).unwrap();

    let reader = ktx2::Reader::new(file.as_slice()).unwrap();
    assert_eq!(reader.header().format, Some(ktx2::Format::BC5_UNORM_BLOCK));
    assert_eq!(
        reader.transfer_function(),
        Some(ktx2::TransferFunction::Linear)
    );
    assert_eq!(reader.header().level_count, 8);

    // Normal maps are loaded with `is_srgb: false`.
    let image = Image::from_buffer(
        &file,
        ImageType::Extension("ktx2"),
        CompressedImageFormats::BC,
        false,
        ImageSampler::Default,
        RenderAssetUsages::default(),
    )
    .unwrap();
    assert_eq!(image.texture_descriptor.format, TextureFormat::Bc5RgUnorm);
    assert_eq!(image.texture_descriptor.mip_level_count, 8);
    assert_eq!(
        (
            image.texture_descriptor.size.width,
            image.texture_descriptor.size.height
        ),
        (128, 64)
    );
}
