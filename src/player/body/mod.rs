/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The player's body: a character (`crate::character`) standing where the
//! controller's capsule is, feet at the capsule's base, turning with the
//! view.
//!
//! Which character it is comes from the settings (`player_character`).
//! Its files are loaded while the world loads, so the capsule and the eye
//! height are those of the body from the first frame: its height and eye
//! point are measured from the skeleton ([`BodyMeasurements`]); the
//! capsule's radius is the same for every body ([`Movement`]). When the
//! character changes while playing, the capsule is refitted with the feet
//! where they were.

mod animate;
mod notes;
mod pack;
mod upper;

use avian3d::prelude::*;
use bevy::{
    camera::visibility::RenderLayers,
    gltf::{Gltf, GltfNode},
    prelude::*,
};

use super::{
    BodyShape, Facing, Form, Lie, Movement, Player, PlayerLook, Posture, Stance, body_rotation,
};
use crate::{
    app::AppState,
    character::{
        debug::{Inspected, OwnerNotes},
        model::{
            AssembleSystems, Assembled, Character, CharacterLibrary, CharacterLod, Detail,
            MeshNode, part_files,
        },
        skeleton::{BodyMeasurements, RestPose},
    },
    core::{Settings, loading::required},
    render::OWN_HEAD_LAYER,
};

/// Which character the player is: an id of `characters.ron`. Follows the
/// `player_character` setting.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct PlayerCharacter(pub String);

/// The measurements of the player's character, known before the player
/// exists.
#[derive(Resource, Clone, Copy, Debug)]
pub struct PlayerMeasured(pub BodyMeasurements);

/// Marks the character that is the player's body (a child of the player).
#[derive(Component, Clone, Copy, Debug)]
pub struct PlayerBody;

/// The files of the player's character, held so they stay loaded.
#[derive(Resource, Clone, Debug)]
struct Preloaded {
    id: String,
    /// The body's nearest level first.
    files: Vec<Handle<Gltf>>,
}

pub(super) fn build(app: &mut App) {
    app.add_systems(Startup, choose)
        .add_systems(Update, preload.run_if(in_state(AppState::Loading)))
        .add_systems(
            Update,
            (
                follow_settings,
                adopt_character,
                change_character,
                refit,
                face_the_view,
                animate::animate,
                animate::fit_seat,
                upper::drive,
                notes::write_notes,
            )
                .chain()
                .run_if(in_state(AppState::InGame)),
        )
        .add_systems(Update, hide_own_head.after(AssembleSystems))
        .add_systems(
            Update,
            (pack::wear_pack, pack::hide_own_pack)
                .chain()
                .after(AssembleSystems)
                .run_if(in_state(AppState::InGame)),
        );
}

/// True once the player's body can be measured (the world waits for it).
pub fn measured(measured: Option<Res<PlayerMeasured>>) -> bool {
    measured.is_some()
}

fn choose(mut commands: Commands, settings: Res<Settings>, chosen: Option<Res<PlayerCharacter>>) {
    // Something else (a test run) may have chosen already.
    if chosen.is_none() {
        commands.insert_resource(PlayerCharacter(settings.player_character.clone()));
    }
}

fn follow_settings(settings: Res<Settings>, mut character: ResMut<PlayerCharacter>) {
    if settings.is_changed() && !settings.is_added() && character.0 != settings.player_character {
        character.0.clone_from(&settings.player_character);
    }
}

/// Loads the character's files and measures its body from the body file.
#[allow(clippy::too_many_arguments)]
fn preload(
    mut commands: Commands,
    character: Res<PlayerCharacter>,
    library: Res<CharacterLibrary>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    preloaded: Option<Res<Preloaded>>,
    measured: Option<Res<PlayerMeasured>>,
) {
    if measured.is_some() {
        return;
    }
    let Some(preloaded) = preloaded.filter(|preloaded| preloaded.id == character.0) else {
        let near = Character {
            id: character.0.clone(),
            detail: Detail::Near,
        };
        let files = part_files(&library, &near).unwrap_or_else(|| {
            panic!(
                "settings: player_character {:?} is not in characters.ron (it has {})",
                character.0,
                library
                    .characters
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        });
        commands.insert_resource(Preloaded {
            id: character.0.clone(),
            files: files
                .into_iter()
                .map(|file| required(asset_server.load(file.path)))
                .collect(),
        });
        return;
    };
    for file in &preloaded.files {
        if asset_server.load_state(file).is_failed() {
            panic!(
                "character {:?}: {:?} did not load",
                character.0,
                asset_server.get_path(file)
            );
        }
        if !asset_server.is_loaded_with_dependencies(file) {
            return;
        }
    }
    let measurements = preloaded
        .files
        .first()
        .and_then(|body| gltfs.get(body))
        .and_then(|body| BodyMeasurements::from_rest(&RestPose::from_gltf(body, &nodes)))
        .unwrap_or_else(|| {
            panic!(
                "character {:?}: the body's skeleton cannot be measured",
                character.0
            )
        });
    info!("player: {} measured: {measurements}", character.0);
    commands.insert_resource(PlayerMeasured(measurements));
}

/// The player's body as a child of the player: feet at the capsule's base.
pub(super) fn player_character(id: &str, look: PlayerLook) -> impl Bundle {
    (
        PlayerBody,
        // The character panel (F5) looks at the player's own body.
        Inspected,
        OwnerNotes::default(),
        Name::new("Player body"),
        Character {
            id: id.to_owned(),
            detail: Detail::Near,
        },
        // The body the camera looks out of is never seen from far away.
        CharacterLod::Fixed(0),
        // The player's transform is the point under the body's feet.
        Transform::from_rotation(Facing { yaw: look.yaw }.rotation()),
    )
}

/// The body was made another character directly (the character panel):
/// the player is that character now.
fn adopt_character(
    body: Single<&Character, (With<PlayerBody>, Changed<Character>)>,
    mut wanted: ResMut<PlayerCharacter>,
) {
    if !wanted.is_changed() && wanted.0 != body.id {
        wanted.0.clone_from(&body.id);
    }
}

fn change_character(
    wanted: Res<PlayerCharacter>,
    mut body: Single<&mut Character, With<PlayerBody>>,
) {
    if wanted.is_changed() && body.id != wanted.0 {
        info!("player: now {}", wanted.0);
        body.id.clone_from(&wanted.0);
    }
}

/// The player's body, when it has just been measured.
type Remeasured = (With<PlayerBody>, Changed<BodyMeasurements>);

type Refitted<'a> = (
    &'a mut BodyMeasurements,
    &'a mut Collider,
    &'a mut BodyShape,
    &'a mut Stance,
    &'a mut Posture,
);

/// Fits the capsule to a body that has turned out to be of another height
/// (the character was changed), keeping the feet where they are.
fn refit(
    mut commands: Commands,
    movement: Res<Movement>,
    body: Single<&BodyMeasurements, Remeasured>,
    player: Single<Refitted, (With<Player>, Without<PlayerBody>)>,
) {
    let new = *body;
    let (mut measurements, mut collider, mut shape, mut stance, mut posture) = player.into_inner();
    if *measurements == *new {
        return;
    }
    // The new body starts on its feet, at the stance the old one held.
    stance.prone = false;
    *posture = Posture::Upright;
    *shape = BodyShape::new(
        &movement,
        new,
        Form::Upright {
            height: movement.capsule_height(new, stance.height),
        },
    );
    *collider = shape.collider();
    *measurements = *new;
    commands.insert_resource(PlayerMeasured(*new));
    info!("player: refitted: {new}");
}

/// Takes the head of the player's body (head, eyes, teeth, lashes, hair,
/// brows, beard) out of the first-person camera's sight. It moves to the
/// layer that the lights still draw, so the shadow keeps its head
/// (`render::layers`).
fn hide_own_head(
    mut commands: Commands,
    body: Query<Entity, (With<PlayerBody>, Added<Assembled>)>,
    children: Query<&Children>,
    nodes: Query<(&MeshNode, &Children)>,
    layers: Query<Option<&RenderLayers>, With<Mesh3d>>,
) {
    for body in &body {
        for entity in children.iter_descendants(body) {
            let Ok((node, primitives)) = nodes.get(entity) else {
                continue;
            };
            if !node.kind.of_head() {
                continue;
            }
            for &primitive in primitives {
                let Ok(now) = layers.get(primitive) else {
                    continue;
                };
                commands.entity(primitive).insert(
                    now.cloned()
                        .unwrap_or_default()
                        .without(0)
                        .with(OWN_HEAD_LAYER),
                );
            }
        }
    }
}

/// The body faces where the player does (`stance::turn`): with the view,
/// and in free-fly as it was left. Prone, it lies along the ground.
fn face_the_view(
    player: Single<(&Facing, &Posture, &Lie), With<Player>>,
    mut body: Single<&mut Transform, With<PlayerBody>>,
) {
    let (facing, posture, lie) = *player;
    let rotation = body_rotation(*facing, *posture, *lie);
    if body.rotation != rotation {
        body.rotation = rotation;
    }
}
