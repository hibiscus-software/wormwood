/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Test characters: `WORMWOOD_CHARACTER=<id>,<x>,<z>` stands the character
//! `<id>` of `assets/data/characters.ron` at that place, facing south. More
//! follow after `;` (`a,<x>,<z>;b,<x>,<z>`); `<id>:far` loads a character
//! the way a distant one is loaded, without its first level of detail.
//!
//! `WORMWOOD_PLAYER_CHARACTER=<id>` makes the player that character for
//! the run, whatever the settings say.
//!
//! `WORMWOOD_CHARACTER_LOD=<0|1|2>` holds the test characters at that level
//! of detail instead of going by distance.
//!
//! `WORMWOOD_CHARACTER_BARE=1` takes the garments off every character.
//!
//! `WORMWOOD_CHARACTER_MORPH=<name>:<weight>[,...]` sets morph targets on
//! every character (`jaw_open:0.7,blink_l:1`).
//!
//! `WORMWOOD_CHARACTER_COLOUR=<what>:<r>,<g>,<b>[/...][;...]` sets colour
//! parameters (linear) on the test characters, one `;` entry for each in
//! order; `<what>` is `skin`, `iris` or `hair`, and an empty entry leaves a
//! character as its data has it (`skin:0.8,0.7,0.6/iris:0.3,0.6,1.2;;`).
//!
//! `WORMWOOD_CHARACTER_PACK=<model>` hangs that model (an asset path to a
//! glTF file) on the pack socket of every character, as it is, with no
//! fitting. With or without it, the log says where the pack socket of each
//! character lies once it stands, which is what a pack has to be fitted to.
//!
//! `WORMWOOD_CHARACTER_PANEL=1` opens the character panel (F5),
//! `WORMWOOD_CHARACTER_SKELETON=1` draws the skeleton of the character it
//! looks at and `WORMWOOD_CHARACTER_HEAD=1` draws that character's head
//! for its own camera too.
//!
//! `WORMWOOD_CHARACTER_SWITCH=<id>` makes the character the panel looks
//! at (the player's body) that character a little into the run, the way
//! the panel's first row does, to try a change while the game runs.
//!
//! `WORMWOOD_CHARACTER_NONE=1` removes every character, the player's body
//! included, as soon as the game starts: the run to compare a frame time
//! against.
//!
//! Every character, these and the player's, gets a summary in the log once
//! it and its textures have loaded: triangles by level of detail, joints,
//! morph targets and their memory, texture memory. Anything the loader
//! turns down is logged too.
//!
//! The characters themselves are `crate::character`'s; this is only the
//! view on them (docs/decisions/0009c-metahuman.md, "Load test").

use std::collections::{BTreeMap, HashSet};

use bevy::{
    asset::{AssetLoadFailedEvent, UntypedAssetId},
    gltf::{Gltf, GltfAssetLabel},
    mesh::skinning::SkinnedMesh,
    prelude::*,
};

use crate::{
    app::AppState,
    character::{
        debug::{DrawHead, Inspected, SkeletonGizmos},
        materials::{BoundTextures, CharacterColours},
        model::{Assembled, Character, CharacterLod, CharacterPart, Detail, MeshNode},
        morphs::CharacterMorphs,
        skeleton::{BodyMeasurements, Bone, CharacterSkeleton, Socket},
        wearables::Wearing,
    },
    input::OpenPanel,
    player::PlayerCharacter,
    world::terrain::Heightmap,
};

const ENV_VAR: &str = "WORMWOOD_CHARACTER";
const PLAYER_ENV_VAR: &str = "WORMWOOD_PLAYER_CHARACTER";
const LOD_ENV_VAR: &str = "WORMWOOD_CHARACTER_LOD";
const BARE_ENV_VAR: &str = "WORMWOOD_CHARACTER_BARE";
const MORPH_ENV_VAR: &str = "WORMWOOD_CHARACTER_MORPH";
const COLOUR_ENV_VAR: &str = "WORMWOOD_CHARACTER_COLOUR";
const PACK_ENV_VAR: &str = "WORMWOOD_CHARACTER_PACK";
const PANEL_ENV_VAR: &str = "WORMWOOD_CHARACTER_PANEL";
const SKELETON_ENV_VAR: &str = "WORMWOOD_CHARACTER_SKELETON";
const HEAD_ENV_VAR: &str = "WORMWOOD_CHARACTER_HEAD";
const SWITCH_ENV_VAR: &str = "WORMWOOD_CHARACTER_SWITCH";
const NONE_ENV_VAR: &str = "WORMWOOD_CHARACTER_NONE";
/// Frames into the game at which the switch is made.
const SWITCH_FRAME: u32 = 90;

/// A test character: its place in the list asked for.
#[derive(Component, Clone, Copy, Debug)]
struct TestCharacter(usize);

#[derive(Clone, Debug)]
struct CharacterAt {
    id: String,
    detail: Detail,
    place: Vec2,
}

/// The characters asked for, in the order given.
#[derive(Resource, Clone, Debug, Default)]
struct Characters(Vec<CharacterAt>);

/// The summary of this character has been logged.
#[derive(Component)]
struct Reported;

pub(super) fn build(app: &mut App) {
    let characters = std::env::var(ENV_VAR).map_or_else(|_| Vec::new(), |spec| parse(&spec));
    if let Ok(id) = std::env::var(PLAYER_ENV_VAR) {
        app.insert_resource(PlayerCharacter(id.trim().to_owned()));
    }
    app.insert_resource(Characters(characters))
        .add_systems(OnEnter(AppState::InGame), (spawn, open_views))
        .add_systems(
            Update,
            (
                report,
                check_pack,
                // Its frames are frames of play.
                switch.run_if(crate::app::play_begun),
                remove_all.run_if(|| switched_on(NONE_ENV_VAR)),
                force_morphs,
                undress.run_if(|| switched_on(BARE_ENV_VAR)),
                force_colours,
                rejected::<Gltf>,
                rejected::<Image>,
                rejected::<Mesh>,
            )
                .run_if(in_state(AppState::InGame)),
        );
}

fn parse(spec: &str) -> Vec<CharacterAt> {
    spec.split(';')
        .map(|one| {
            let parts: Vec<&str> = one.split(',').map(str::trim).collect();
            let parsed = match parts[..] {
                [id, x, z] => x
                    .parse::<f32>()
                    .ok()
                    .zip(z.parse::<f32>().ok())
                    .map(|(x, z)| (id, x, z)),
                _ => None,
            };
            let Some((id, x, z)) = parsed else {
                panic!("{ENV_VAR} must be <id>[:far],<x>,<z>[;...], got {spec:?}");
            };
            let (id, detail) = match id.strip_suffix(":far") {
                Some(id) => (id, Detail::Far),
                None => (id, Detail::Near),
            };
            CharacterAt {
                id: id.to_owned(),
                detail,
                place: Vec2::new(x, z),
            }
        })
        .collect()
}

fn spawn(mut commands: Commands, characters: Res<Characters>, heightmap: Res<Heightmap>) {
    let _span = crate::core::profile::span("debug::character::spawn");
    let lod = std::env::var(LOD_ENV_VAR).ok().map(|level| {
        let level = level
            .trim()
            .parse::<u8>()
            .unwrap_or_else(|_| panic!("{LOD_ENV_VAR} must be a level, got {level:?}"));
        CharacterLod::Fixed(level)
    });
    for (index, at) in characters.0.iter().enumerate() {
        let ground = heightmap.height_at(at.place.x, at.place.y);
        commands.spawn((
            Name::new(format!("Test character {}", at.id)),
            TestCharacter(index),
            lod.unwrap_or_default(),
            Character {
                id: at.id.clone(),
                detail: at.detail,
            },
            // Characters face +Z, which is south here.
            Transform::from_xyz(at.place.x, ground, at.place.y),
        ));
    }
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

const MIB: f64 = 1_048_576.0;

/// A character that is whole and has no summary yet.
type Unreported = (With<Assembled>, Without<Reported>);

/// What the summary of a character reads from it.
type Summary<'a> = (
    Entity,
    &'a Character,
    &'a Children,
    Option<&'a BodyMeasurements>,
    Option<&'a CharacterMorphs>,
);

/// Logs what was loaded, once a character and its textures are in.
#[allow(clippy::too_many_arguments)]
fn report(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    characters: Query<Summary, Unreported>,
    parts: Query<&BoundTextures, With<CharacterPart>>,
    children: Query<&Children>,
    nodes: Query<&MeshNode>,
    drawn: Query<(&Mesh3d, Option<&SkinnedMesh>)>,
    skeletons: Query<&Assembled>,
    parents: Query<&ChildOf>,
    meshes: Res<Assets<Mesh>>,
    images: Res<Assets<Image>>,
) {
    for (root, character, part_entities, measurements, morphs) in &characters {
        let bound: Vec<&BoundTextures> = part_entities
            .iter()
            .filter_map(|part| parts.get(part).ok())
            .collect();
        let loaded = bound
            .iter()
            .flat_map(|bound| &bound.0)
            .all(|handle| asset_server.is_loaded(handle));
        if bound.is_empty() || !loaded {
            continue;
        }
        let mut triangles: BTreeMap<u8, BTreeMap<String, usize>> = BTreeMap::new();
        let mut morph_bytes: BTreeMap<u8, u64> = BTreeMap::new();
        let mut morph_targets = 0usize;
        let mut joints = 0usize;
        let mut primitives = 0usize;
        // Meshes that would not move with the body: without a skin, or
        // with a joint that is not one of the body's skeleton.
        let skeleton = skeletons.get(root).map(|assembled| assembled.skeleton);
        let mut loose: Vec<String> = Vec::new();
        for node in children.iter_descendants(root) {
            let Ok(MeshNode { part, lod, .. }) = nodes.get(node) else {
                continue;
            };
            for entity in children.iter_descendants(node) {
                let Ok((mesh, skin)) = drawn.get(entity) else {
                    continue;
                };
                let Some(mesh) = meshes.get(&mesh.0) else {
                    continue;
                };
                primitives += 1;
                let count = mesh.indices().map_or(0, |indices| indices.len() / 3);
                *triangles
                    .entry(*lod)
                    .or_default()
                    .entry(part.clone())
                    .or_default() += count;
                match skin {
                    Some(skin) => {
                        joints = joints.max(skin.joints.len());
                        let strays = skin
                            .joints
                            .iter()
                            .filter(|&&joint| {
                                !parents
                                    .iter_ancestors(joint)
                                    .any(|ancestor| Ok(ancestor) == skeleton)
                            })
                            .count();
                        if strays > 0 {
                            loose.push(format!("{part}_LOD{lod} ({strays} stray joints)"));
                        }
                    }
                    None => loose.push(format!("{part}_LOD{lod} (no skin)")),
                }
                if let Some(names) = mesh.morph_target_names() {
                    morph_targets = morph_targets.max(names.len());
                }
                // One position, normal and tangent offset for every vertex
                // of every target, as the renderer uploads them.
                if let Ok(targets) = mesh.try_morph_targets() {
                    *morph_bytes.entry(*lod).or_default() +=
                        std::mem::size_of_val(targets.as_slice()) as u64;
                }
            }
        }
        let mut seen: HashSet<UntypedAssetId> = HashSet::new();
        let mut texture_bytes = 0u64;
        let mut rows = Vec::new();
        for handle in bound.iter().flat_map(|bound| &bound.0) {
            if !seen.insert(handle.id().untyped()) {
                continue;
            }
            let Some(image) = images.get(handle) else {
                continue;
            };
            let bytes = image_bytes(image);
            texture_bytes += bytes;
            let size = image.texture_descriptor.size;
            rows.push(format!(
                "    {} {}x{} {:?} {} mips, {:.1} MiB",
                asset_server
                    .get_path(handle.id())
                    .map_or_else(|| "?".to_owned(), |path| path.to_string()),
                size.width,
                size.height,
                image.texture_descriptor.format,
                image.texture_descriptor.mip_level_count,
                bytes as f64 / MIB
            ));
        }
        info!(
            "character {} ({:?}) loaded: {primitives} primitives, {joints} joints, up to {morph_targets} morph targets",
            character.id, character.detail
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
            seen.len(),
            texture_bytes as f64 / MIB
        );
        rows.sort();
        for row in &rows {
            info!("{row}");
        }
        let by_level: Vec<String> = morph_bytes
            .iter()
            .map(|(level, bytes)| format!("LOD{level} {:.1}", *bytes as f64 / MIB))
            .collect();
        info!(
            "  morph target data: {:.1} MiB on the GPU ({})",
            morph_bytes.values().sum::<u64>() as f64 / MIB,
            by_level.join(", ")
        );
        if !loose.is_empty() {
            error!("  not bound to the body's skeleton: {}", loose.join(", "));
        }
        match morphs {
            Some(morphs) => {
                let names: Vec<&str> = morphs.names().collect();
                info!("  morphs by name: {}", names.join(", "));
            }
            None => warn!("  no named morphs"),
        }
        match measurements {
            Some(measurements) => info!("  measured: {measurements}"),
            None => warn!("  not measured: the skeleton lacks a joint"),
        }
        commands.entity(root).insert(Reported);
    }
}

/// True if the switch is set to 1.
fn switched_on(name: &str) -> bool {
    std::env::var(name).is_ok_and(|value| value.trim() == "1")
}

/// Opens what the panel switches ask for.
fn open_views(
    mut open: ResMut<OpenPanel>,
    mut draw_head: ResMut<DrawHead>,
    mut gizmos: ResMut<GizmoConfigStore>,
) {
    if switched_on(PANEL_ENV_VAR) {
        *open = OpenPanel::Character;
    }
    if switched_on(SKELETON_ENV_VAR) {
        gizmos.config_mut::<SkeletonGizmos>().0.enabled = true;
    }
    if switched_on(HEAD_ENV_VAR) {
        draw_head.0 = true;
    }
}

/// Removes every character there is.
fn remove_all(mut commands: Commands, characters: Query<Entity, With<Character>>) {
    for character in &characters {
        info!("character: removed for the run");
        commands.entity(character).despawn();
    }
}

/// Changes the inspected character once, some frames into the game.
fn switch(mut inspected: Query<&mut Character, With<Inspected>>, mut frame: Local<u32>) {
    let Ok(id) = std::env::var(SWITCH_ENV_VAR) else {
        return;
    };
    *frame += 1;
    if *frame == SWITCH_FRAME {
        for mut character in &mut inspected {
            info!("character: {} becomes {}", character.id, id.trim());
            character.id = id.trim().to_owned();
        }
    }
}

/// A character whose pack socket has been looked at.
#[derive(Component, Clone, Copy, Debug)]
struct PackChecked;

/// Frames a character has to have been shown for before its socket is
/// read: it is shown once it stands, and its joints' places in the world
/// follow at the end of that frame.
const FRAMES_SHOWN: u8 = 4;

/// A character whose pack socket has not been looked at.
type Unchecked<'a> = (
    Entity,
    &'a Character,
    &'a CharacterSkeleton,
    &'a GlobalTransform,
    &'a Visibility,
);

/// Says where the pack socket of each standing character lies, and hangs
/// the requested model on it.
fn check_pack(
    mut commands: Commands,
    characters: Query<Unchecked, Without<PackChecked>>,
    places: Query<&GlobalTransform>,
    asset_server: Res<AssetServer>,
    mut shown: Local<bevy::platform::collections::HashMap<Entity, u8>>,
) {
    for (root, character, skeleton, place, visibility) in &characters {
        if *visibility == Visibility::Hidden {
            continue;
        }
        let frames = shown.entry(root).or_default();
        *frames += 1;
        if *frames < FRAMES_SHOWN {
            continue;
        }
        shown.remove(&root);
        commands.entity(root).insert(PackChecked);
        let joint = |bone: Bone| {
            skeleton
                .get(bone)
                .and_then(|entity| places.get(entity).ok())
        };
        let (Some(socket), Some(spine)) = (
            joint(Bone::Socket(Socket::Pack)),
            joint(Bone::Socket(Socket::Pack).parent().unwrap_or(Bone::ROOT)),
        ) else {
            warn!("character {}: no pack socket", character.id);
            continue;
        };
        // In the body's space (x to its left, y up, z the way it faces)
        // and in the space of the joint the socket hangs on.
        let in_body = place.affine().inverse() * socket.affine();
        let in_joint = spine.affine().inverse() * socket.affine();
        let (_, turn, at) = in_body.to_scale_rotation_translation();
        let (_, _, from_joint) = in_joint.to_scale_rotation_translation();
        let (yaw, pitch, roll) = turn.to_euler(EulerRot::YXZ);
        info!(
            "character {} pack socket: at {:.4} {:.4} {:.4} m in the body, turned {:.1} {:.1} {:.1} deg \
             (yaw, pitch, roll), {:.4} {:.4} {:.4} m from its joint",
            character.id,
            at.x,
            at.y,
            at.z,
            yaw.to_degrees(),
            pitch.to_degrees(),
            roll.to_degrees(),
            from_joint.x,
            from_joint.y,
            from_joint.z,
        );
        if let (Ok(path), Some(socket)) = (
            std::env::var(PACK_ENV_VAR),
            skeleton.get(Bone::Socket(Socket::Pack)),
        ) {
            let scene =
                asset_server.load(GltfAssetLabel::Scene(0).from_asset(path.trim().to_owned()));
            commands.spawn((
                Name::new("Pack"),
                WorldAssetRoot(scene),
                Transform::default(),
                Visibility::default(),
                ChildOf(socket),
            ));
            info!(
                "character {}: {} hung on the pack socket, unfitted",
                character.id,
                path.trim()
            );
        }
    }
}

/// Takes the garments off every character as it is dressed.
fn undress(mut characters: Query<&mut Wearing, Added<Wearing>>) {
    for mut wearing in &mut characters {
        wearing.0.clear();
    }
}

/// Sets the morph targets `WORMWOOD_CHARACTER_MORPH` names on every
/// character as it becomes ready.
fn force_morphs(mut characters: Query<&mut CharacterMorphs, Added<CharacterMorphs>>) {
    let Ok(spec) = std::env::var(MORPH_ENV_VAR) else {
        return;
    };
    for mut morphs in &mut characters {
        for entry in spec.split(',') {
            let (name, weight) = entry
                .split_once(':')
                .and_then(|(name, weight)| Some((name.trim(), weight.trim().parse::<f32>().ok()?)))
                .unwrap_or_else(|| {
                    panic!("{MORPH_ENV_VAR} must be <name>:<weight>, got {entry:?}")
                });
            if !morphs.set(name, weight) {
                warn!("character: no morph target {name:?}");
            }
        }
    }
}

/// Sets the colours `WORMWOOD_CHARACTER_COLOUR` gives each test character
/// once it has the ones of its data.
fn force_colours(
    mut characters: Query<(&TestCharacter, &mut CharacterColours), Added<CharacterColours>>,
) {
    let Ok(spec) = std::env::var(COLOUR_ENV_VAR) else {
        return;
    };
    let entries: Vec<&str> = spec.split(';').collect();
    for (test, mut colours) in &mut characters {
        let Some(entry) = entries.get(test.0) else {
            continue;
        };
        for one in entry.split('/').filter(|one| !one.trim().is_empty()) {
            let parsed = one.split_once(':').and_then(|(what, rgb)| {
                let rgb: Vec<f32> = rgb
                    .split(',')
                    .map(|part| part.trim().parse::<f32>())
                    .collect::<Result<_, _>>()
                    .ok()?;
                match rgb[..] {
                    [r, g, b] => Some((what.trim(), Vec3::new(r, g, b))),
                    _ => None,
                }
            });
            match parsed {
                Some(("skin", colour)) => colours.skin_tint = colour,
                Some(("iris", colour)) => colours.set_iris(colour),
                Some(("hair", colour)) => colours.set_hair(colour),
                _ => panic!(
                    "{COLOUR_ENV_VAR} must be <skin|iris|hair>:<r>,<g>,<b>[/...][;...], got {one:?}"
                ),
            }
        }
    }
}

/// Says so when the loader turns part of a character down.
fn rejected<A: Asset>(mut failures: MessageReader<AssetLoadFailedEvent<A>>) {
    for failure in failures.read() {
        error!("asset {} rejected: {}", failure.path, failure.error);
    }
}
