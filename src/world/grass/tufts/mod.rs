/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Meadow plants over the grass: the tall seeding grass, leafy tufts and
//! flowers of handoff M4, cut from one model (`assets/models/meadow/`).
//!
//! Like the blades, nothing is stored per plant. A tuft patch's mesh is
//! slots; the vertex shader runs the recipe for a slot (`recipe`, mirrored
//! in `shaders/grass/tuft_recipe.wesl`), finds what stands there from the
//! tuft field (`field`) and the ground map, and takes that piece's
//! vertices from one buffer (`pieces`).
//!
//! - `recipe`: where a slot is, whether a tuft stands in it, which.
//! - `field`: how thick each class stands at a place, from the land use.
//! - `pieces`: the model's pieces as one buffer.
//! - `mesh`, `patches`, `material`: what is drawn.
//! - `settings`: the budget of each quality tier.
//!
//! See `docs/decisions/0044-meadow-plants.md`.

pub mod field;
pub mod material;
pub mod mesh;
pub mod patches;
pub mod pieces;
pub mod recipe;
pub mod settings;
#[cfg(test)]
mod tests;

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    pbr::MaterialPlugin,
    prelude::*,
    render::{
        render_resource::{
            Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
        },
        storage::ShaderBuffer,
    },
};

use super::generation::GrassField;
use super::render::GrassFrameBuffer;
use crate::core::{
    GraphicsQuality, TextureQuality,
    tiered_textures::{load_tier, tier_name},
    time::WorldClock,
};
use crate::world::map::MapDef;
use crate::world::terrain::{
    Heightmap,
    ground::{GroundMap, GroundMapImage},
};
use crate::world::wind::WindGusts;
use field::TuftField;
use material::{TuftMaterial, TuftParams};
use mesh::TuftMeshes;
use pieces::Pieces;
use recipe::{Class, TUFT_SEED};
use settings::TuftSettings;

/// The one tuft material.
#[derive(Resource, Clone, Debug)]
pub struct TuftMaterialHandle(pub Handle<TuftMaterial>);

pub(super) fn build(app: &mut App) {
    settings::build(app);
    app.add_plugins(MaterialPlugin::<TuftMaterial>::default())
        .init_resource::<TuftMeshes>()
        .add_systems(PostStartup, create.after(super::render::create))
        .add_systems(
            Update,
            (
                follow_settings.run_if(resource_exists_and_changed::<TuftSettings>),
                follow_season,
                patches::keep,
                patches::place,
            )
                .chain()
                .run_if(resource_exists::<TuftMaterialHandle>),
        )
        .add_systems(
            Update,
            follow_textures.run_if(
                resource_exists::<TuftMaterialHandle>.and_then(resource_changed::<TextureQuality>),
            ),
        );
}

/// How far the year's grass has dried on a day: green from late May to
/// August, straw by the end of October and until the spring.
pub fn dried(day_of_year: u32) -> f32 {
    let day = day_of_year as f32;
    let smooth = |a: f32, b: f32| {
        let t = ((day - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    (1.0 - smooth(95.0, 150.0)).max(smooth(215.0, 305.0))
}

/// The season's share of the material: the flowers in bloom and the
/// grass's drying.
fn season(clock: &WorldClock) -> Vec4 {
    let day = clock.local().day_of_year();
    let [yellow, white_blue, poppies] = recipe::bloom(day);
    Vec4::new(yellow, white_blue, poppies, dried(day))
}

fn params(
    heightmap: &Heightmap,
    ground: &GroundMap,
    field: &TuftField,
    settings: &TuftSettings,
    season: Vec4,
) -> TuftParams {
    TuftParams {
        origin: heightmap.origin(),
        ground_texels_per_metre: ground.side() as f32 / ground.size(),
        ground_side: ground.side() as u32,
        heightfield_side: heightmap.side() as u32,
        heightfield_spacing: heightmap.spacing(),
        field_side: field.side() as u32,
        seed: TUFT_SEED,
        slots: UVec4::new(
            settings.slots(Class::Tall),
            settings.slots(Class::Flower),
            settings.slots(Class::Leafy),
            0,
        ),
        range: Vec4::new(settings.range[0], settings.range[1], settings.range[2], 0.0),
        season,
    }
}

fn sheet_sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    }
}

/// A two-layer array of one value, for a map that is not on disk.
fn flat(value: [u8; 4], srgb: bool) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 2,
        },
        TextureDimension::D2,
        [value, value].concat(),
        if srgb {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        },
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    image.sampler = ImageSampler::Descriptor(sheet_sampler());
    image
}

/// The meadow's three arrays at a tier: colour, normal, pack.
fn sheets(
    quality: GraphicsQuality,
    asset_server: &AssetServer,
    images: &mut Assets<Image>,
) -> [Handle<Image>; 3] {
    let tier = tier_name(quality);
    let mut missing = Vec::new();
    let mut get = |name: &str, srgb: bool, fallback: [u8; 4]| {
        let prefix = format!("textures/meadow/meadow_{name}");
        load_tier(asset_server, &prefix, tier, srgb, sheet_sampler()).unwrap_or_else(|path| {
            missing.push(path);
            images.add(flat(fallback, srgb))
        })
    };
    let sheets = [
        get("colour", true, [110, 120, 60, 255]),
        get("normal", false, [128, 128, 255, 255]),
        get("pack", false, [0, 255, 128, 255]),
    ];
    if !missing.is_empty() {
        warn!(
            "meadow plant textures missing ({}); the tufts are plain cards. Run \
             compress_textures --job \"meadow_*\" (see assets/models/meadow/CREDITS.md).",
            missing.join(", ")
        );
    }
    sheets
}

#[expect(clippy::too_many_arguments, reason = "startup wiring of one material")]
fn create(
    mut commands: Commands,
    heightmap: Res<Heightmap>,
    ground: Res<GroundMap>,
    map: Option<Res<MapDef>>,
    (grass, frame, ground_image, gusts): (
        Res<GrassField>,
        Res<GrassFrameBuffer>,
        Res<GroundMapImage>,
        Res<WindGusts>,
    ),
    (settings, quality, clock): (Res<TuftSettings>, Res<TextureQuality>, Res<WorldClock>),
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<TuftMaterial>>,
) {
    let _span = crate::core::profile::span("world::grass::tufts::create");
    let pieces = match Pieces::load() {
        Ok(pieces) => pieces,
        Err(error) => {
            warn!("meadow plants left out: {error}");
            return;
        }
    };
    let field = TuftField::generate(&heightmap, &ground, map.as_deref());
    let [colour, normal, pack] = sheets(quality.0, &asset_server, &mut images);
    let material = materials.add(TuftMaterial {
        params: params(&heightmap, &ground, &field, &settings, season(&clock)),
        frame: frame.0.clone(),
        heightfield: grass.heightfield.clone(),
        ground_map: ground_image.0.clone(),
        field: images.add(field.to_image()),
        gusts: gusts.0.clone(),
        pieces: buffers.add(ShaderBuffer::new(
            pieces.data.clone(),
            RenderAssetUsages::RENDER_WORLD,
        )),
        colour,
        normal,
        pack,
    });
    commands.insert_resource(TuftMaterialHandle(material));
    commands.insert_resource(field);
    commands.insert_resource(pieces);
}

/// A new tier: other slot counts and ranges. The patches are laid again
/// by `patches::keep`.
fn follow_settings(
    settings: Res<TuftSettings>,
    handle: Res<TuftMaterialHandle>,
    mut materials: ResMut<Assets<TuftMaterial>>,
    mut meshes: ResMut<TuftMeshes>,
) {
    if let Some(mut material) = materials.get_mut(&handle.0) {
        let slots = UVec4::new(
            settings.slots(Class::Tall),
            settings.slots(Class::Flower),
            settings.slots(Class::Leafy),
            0,
        );
        material.params.slots = slots;
        material.params.range =
            Vec4::new(settings.range[0], settings.range[1], settings.range[2], 0.0);
    }
    meshes.clear();
}

/// The day's bloom and drying into the material, when they change.
fn follow_season(
    clock: Res<WorldClock>,
    handle: Res<TuftMaterialHandle>,
    mut materials: ResMut<Assets<TuftMaterial>>,
    mut last: Local<Option<u32>>,
) {
    let day = clock.local().day_of_year();
    if *last == Some(day) {
        return;
    }
    *last = Some(day);
    let season = season(&clock);
    if materials
        .get(&handle.0)
        .is_some_and(|material| material.params.season != season)
        && let Some(mut material) = materials.get_mut(&handle.0)
    {
        material.params.season = season;
    }
}

/// A new texture tier: the sheets of that tier.
fn follow_textures(
    quality: Res<TextureQuality>,
    asset_server: Res<AssetServer>,
    handle: Res<TuftMaterialHandle>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<TuftMaterial>>,
) {
    let [colour, normal, pack] = sheets(quality.0, &asset_server, &mut images);
    if let Some(mut material) = materials.get_mut(&handle.0) {
        material.colour = colour;
        material.normal = normal;
        material.pack = pack;
    }
}
