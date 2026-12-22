/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Test characters: `WORMWOOD_CHARACTER=<name>,<x>,<z>` loads
//! `models/character/<name>/<name>.glb` (made by `tools/metahuman`) and
//! stands it at that place, facing south; the first one gets a plain
//! capsule the size of the player's beside it. More characters follow
//! after `;` (`a,<x>,<z>;b,<x>,<z>`). Only the first level of detail is
//! shown. Once everything a character needs has loaded, a summary goes to
//! the log: triangles by level of detail, joints, morph targets, texture
//! memory, and anything the loader turned down.
//!
//! This is the load test of the MetaHuman pilot
//! (docs/decisions/0009c-metahuman.md): the file is shown with Bevy's
//! standard material as the loader builds it. The file links no image:
//! each material names its maps in its glTF `extras`, and the texture
//! quality tier picks the KTX2 files under `textures/character/<name>/`.
//! Character shading, level-of-detail switching and animation come in
//! later stages.

use std::collections::{BTreeMap, HashMap, HashSet};

use bevy::{
    asset::{AssetLoadFailedEvent, UntypedAssetId},
    gltf::{Gltf, GltfAssetLabel, GltfMaterialExtras},
    image::{ImageAddressMode, ImageFilterMode, ImageSamplerDescriptor},
    mesh::skinning::SkinnedMesh,
    prelude::*,
    world_serialization::WorldInstanceReady,
};

use crate::{
    app::AppState,
    core::{
        TextureQuality,
        tiered_textures::{load_tier, tier_name},
    },
    player::{PLAYER_HEIGHT, PLAYER_RADIUS},
    world::terrain::Heightmap,
};

const ENV_VAR: &str = "WORMWOOD_CHARACTER";
/// How far to the side of the character the reference capsule stands, metres.
const CAPSULE_OFFSET: f32 = 0.9;

#[derive(Clone, Debug)]
struct CharacterAt {
    name: String,
    place: Vec2,
}

/// The characters asked for, in the order given.
#[derive(Resource, Clone, Debug)]
struct Characters(Vec<CharacterAt>);

/// The loaded character, until its summary has been logged.
#[derive(Component)]
struct TestCharacter {
    name: String,
    scene: Handle<WorldAsset>,
    /// The tiered textures bound to its materials, once the file is in.
    textures: Option<Vec<Handle<Image>>>,
    reported: bool,
}

pub(super) fn build(app: &mut App) {
    let Ok(spec) = std::env::var(ENV_VAR) else {
        return;
    };
    let characters: Vec<CharacterAt> = spec
        .split(';')
        .map(|one| {
            let parts: Vec<&str> = one.split(',').map(str::trim).collect();
            let parsed = match parts[..] {
                [name, x, z] => x
                    .parse::<f32>()
                    .ok()
                    .zip(z.parse::<f32>().ok())
                    .map(|(x, z)| (name, x, z)),
                _ => None,
            };
            let Some((name, x, z)) = parsed else {
                panic!("{ENV_VAR} must be <name>,<x>,<z>[;<name>,<x>,<z>...], got {spec:?}");
            };
            CharacterAt {
                name: name.to_owned(),
                place: Vec2::new(x, z),
            }
        })
        .collect();
    app.insert_resource(Characters(characters))
        .add_systems(OnEnter(AppState::InGame), spawn)
        .add_systems(
            Update,
            (
                report,
                rejected::<Gltf>,
                rejected::<Image>,
                rejected::<Mesh>,
            )
                .run_if(in_state(AppState::InGame)),
        );
}

fn spawn(
    mut commands: Commands,
    characters: Res<Characters>,
    heightmap: Res<Heightmap>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let _span = crate::core::profile::span("debug::character::spawn");
    for at in &characters.0 {
        let ground = heightmap.height_at(at.place.x, at.place.y);
        let feet = Vec3::new(at.place.x, ground, at.place.y);
        let path = format!("models/character/{0}/{0}.glb", at.name);
        let scene = asset_server.load(GltfAssetLabel::Scene(0).from_asset(path));
        commands
            .spawn((
                Name::new(format!("Test character {}", at.name)),
                TestCharacter {
                    name: at.name.clone(),
                    scene: scene.clone(),
                    textures: None,
                    reported: false,
                },
                WorldAssetRoot(scene),
                // glTF characters face +Z, which is south here.
                Transform::from_translation(feet),
            ))
            .observe(show_first_level)
            .observe(bind_textures);
    }

    let Some(first) = characters.0.first() else {
        return;
    };
    let feet = Vec3::new(
        first.place.x,
        heightmap.height_at(first.place.x, first.place.y),
        first.place.y,
    );
    let capsule_ground = heightmap.height_at(feet.x + CAPSULE_OFFSET, feet.z);
    commands.spawn((
        Name::new("Player-sized capsule"),
        Mesh3d(meshes.add(Capsule3d::new(
            PLAYER_RADIUS,
            PLAYER_HEIGHT - 2.0 * PLAYER_RADIUS,
        ))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.45, 0.45, 0.45),
            perceptual_roughness: 0.8,
            ..default()
        })),
        Transform::from_xyz(
            feet.x + CAPSULE_OFFSET,
            capsule_ground + 0.5 * PLAYER_HEIGHT,
            feet.z,
        ),
    ));
}

/// The level of detail a node belongs to, from its `_LOD<n>` suffix.
fn level_of(name: &str) -> Option<u32> {
    let (_, level) = name.rsplit_once("_LOD")?;
    level.parse().ok()
}

/// The file holds every level of detail as its own nodes; nothing switches
/// them yet, so all but the first are hidden.
fn show_first_level(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    names: Query<&Name>,
) {
    for entity in children.iter_descendants(ready.entity) {
        if let Ok(name) = names.get(entity)
            && level_of(name.as_str()).is_some_and(|level| level > 0)
        {
            commands.entity(entity).insert(Visibility::Hidden);
        }
    }
}

fn sampler() -> ImageSamplerDescriptor {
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

/// Gives every material the textures it names, at the quality tier.
///
/// A material's glTF `extras` is a map of `base_color`, `normal`, `orm`
/// (occlusion, roughness, metallic) and `scatter` to file stems; the last
/// has no place in the standard material and waits for the skin shader.
#[allow(clippy::too_many_arguments)]
fn bind_textures(
    ready: On<WorldInstanceReady>,
    quality: Res<TextureQuality>,
    asset_server: Res<AssetServer>,
    children: Query<&Children>,
    named: Query<(&GltfMaterialExtras, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut characters: Query<&mut TestCharacter>,
) {
    let Ok(mut character) = characters.get_mut(ready.entity) else {
        return;
    };
    let tier = tier_name(quality.0);
    let mut done = HashSet::new();
    let mut textures = Vec::new();
    for entity in children.iter_descendants(ready.entity) {
        let Ok((extras, material)) = named.get(entity) else {
            continue;
        };
        if !done.insert(material.id()) {
            continue;
        }
        // A JSON object of strings is also a RON map.
        let maps: HashMap<String, String> = match ron::from_str(&extras.value) {
            Ok(maps) => maps,
            Err(error) => {
                error!("character: material extras {:?}: {error}", extras.value);
                continue;
            }
        };
        let Some(mut material) = materials.get_mut(&material.0) else {
            continue;
        };
        let mut load = |key: &str, srgb: bool| {
            let stem = maps.get(key)?;
            let prefix = format!("textures/character/{}/{stem}", character.name);
            match load_tier(&asset_server, &prefix, tier, srgb, sampler()) {
                Ok(handle) => {
                    textures.push(handle.clone());
                    Some(handle)
                }
                Err(path) => {
                    error!("character: texture {path} is missing");
                    None
                }
            }
        };
        material.base_color_texture = load("base_color", true);
        material.normal_map_texture = load("normal", false);
        let orm = load("orm", false);
        material.occlusion_texture = orm.clone();
        material.metallic_roughness_texture = orm;
    }
    character.textures = Some(textures);
}

/// Bytes an image takes on the GPU: every mip of its descriptor, counted
/// in the format's blocks (4 x 4 texels for the compressed formats).
fn image_bytes(image: &Image) -> u64 {
    let size = image.texture_descriptor.size;
    let format = image.texture_descriptor.format;
    let block = format.block_copy_size(None).unwrap_or(4) as u64;
    let (block_width, block_height) = format.block_dimensions();
    (0..image.texture_descriptor.mip_level_count)
        .map(|mip| {
            let width = (size.width >> mip).max(1).div_ceil(block_width) as u64;
            let height = (size.height >> mip).max(1).div_ceil(block_height) as u64;
            width * height * size.depth_or_array_layers as u64 * block
        })
        .sum()
}

/// What the summary reads from every drawn primitive.
type Drawn = (
    &'static Mesh3d,
    Option<&'static MeshMaterial3d<StandardMaterial>>,
    Option<&'static SkinnedMesh>,
);

/// Logs what was loaded, once the file and everything it points at are in.
#[allow(clippy::too_many_arguments)]
fn report(
    asset_server: Res<AssetServer>,
    mut characters: Query<(Entity, &mut TestCharacter)>,
    children: Query<&Children>,
    names: Query<&Name>,
    drawn: Query<Drawn>,
    meshes: Res<Assets<Mesh>>,
    materials: Res<Assets<StandardMaterial>>,
    images: Res<Assets<Image>>,
) {
    for (root, mut character) in &mut characters {
        if character.reported || !asset_server.is_loaded_with_dependencies(&character.scene) {
            continue;
        }
        let bound = character
            .textures
            .as_ref()
            .is_some_and(|textures| textures.iter().all(|handle| asset_server.is_loaded(handle)));
        if !bound {
            continue;
        }
        let mut triangles: BTreeMap<u32, BTreeMap<String, usize>> = BTreeMap::new();
        let mut textures: HashSet<UntypedAssetId> = HashSet::new();
        let mut texture_bytes = 0u64;
        let mut texture_rows = Vec::new();
        let mut morph_bytes = 0u64;
        let mut morph_targets = 0usize;
        let mut joints = 0usize;
        let mut primitives = 0usize;
        // Walk down from each named level-of-detail node to its primitives.
        for node in children.iter_descendants(root) {
            let Ok(name) = names.get(node) else {
                continue;
            };
            let Some(level) = level_of(name.as_str()) else {
                continue;
            };
            let part = name
                .as_str()
                .rsplit_once("_LOD")
                .map_or("", |(part, _)| part);
            for entity in std::iter::once(node).chain(children.iter_descendants(node)) {
                let Ok((mesh, material, skin)) = drawn.get(entity) else {
                    continue;
                };
                let Some(mesh) = meshes.get(&mesh.0) else {
                    continue;
                };
                primitives += 1;
                let count = mesh.indices().map_or(0, |indices| indices.len() / 3);
                *triangles
                    .entry(level)
                    .or_default()
                    .entry(part.to_owned())
                    .or_default() += count;
                if let Some(skin) = skin {
                    joints = joints.max(skin.joints.len());
                }
                if let Some(names) = mesh.morph_target_names() {
                    morph_targets = morph_targets.max(names.len());
                }
                // One position, normal and tangent offset for every vertex
                // of every target, as the renderer uploads them.
                if let Ok(targets) = mesh.try_morph_targets() {
                    morph_bytes += std::mem::size_of_val(targets.as_slice()) as u64;
                }
                let Some(material) = material.and_then(|m| materials.get(&m.0)) else {
                    continue;
                };
                for handle in [
                    &material.base_color_texture,
                    &material.normal_map_texture,
                    &material.metallic_roughness_texture,
                    &material.occlusion_texture,
                ]
                .into_iter()
                .flatten()
                {
                    if !textures.insert(handle.id().untyped()) {
                        continue;
                    }
                    let Some(image) = images.get(handle) else {
                        continue;
                    };
                    let bytes = image_bytes(image);
                    texture_bytes += bytes;
                    let size = image.texture_descriptor.size;
                    texture_rows.push(format!(
                        "    {} {}x{} {:?} {} mips, {:.1} MiB",
                        asset_server
                            .get_path(handle.id())
                            .map_or_else(|| "?".to_owned(), |path| path.to_string()),
                        size.width,
                        size.height,
                        image.texture_descriptor.format,
                        image.texture_descriptor.mip_level_count,
                        bytes as f64 / 1_048_576.0
                    ));
                }
            }
        }
        info!(
            "character {} loaded: {primitives} primitives, {joints} joints, {morph_targets} morph targets",
            character.name
        );
        for (level, parts) in &triangles {
            let total: usize = parts.values().sum();
            let detail: Vec<String> = parts
                .iter()
                .map(|(part, count)| format!("{part} {count}"))
                .collect();
            info!("  LOD{level}: {total} triangles ({})", detail.join(", "));
        }
        info!(
            "  textures: {} images, {:.1} MiB on the GPU",
            textures.len(),
            texture_bytes as f64 / 1_048_576.0
        );
        texture_rows.sort();
        for row in &texture_rows {
            info!("{row}");
        }
        info!(
            "  morph target data: {:.1} MiB on the GPU",
            morph_bytes as f64 / 1_048_576.0
        );
        character.reported = true;
    }
}

/// Says so when the loader turns part of the character down.
fn rejected<A: Asset>(mut failures: MessageReader<AssetLoadFailedEvent<A>>) {
    for failure in failures.read() {
        error!("character: {} rejected: {}", failure.path, failure.error);
    }
}
