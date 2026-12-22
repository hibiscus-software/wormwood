/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The standing pose. The skeleton rests in an A-pose (arms out); the
//! converter puts a still `stand` clip (arms at the sides, fingers at
//! ease) into every body file, and a character holds it from the moment
//! it is put together. Stage 11's animation takes its place.
//!
//! A character is loaded hidden and is shown here, once the pose has had
//! the frames it needs to reach the joints: nobody is ever seen with their
//! arms out.

use bevy::prelude::*;

use crate::character::model::{Assembled, CharacterPart, CharacterReady};

/// The clip in a body file that holds the standing pose.
const STAND_CLIP: usize = 0;
/// Frames from the clip being there to the joints being posed: the graph
/// is taken up on one, the pose applied on the next, and one to spare.
const FRAMES_TO_POSE: u8 = 3;

/// A character that is put together but not shown yet: it waits for its
/// pose.
#[derive(Component, Clone, Debug)]
struct Posing {
    /// None if the body has no pose to wait for.
    clip: Option<Handle<AnimationClip>>,
    frames: u8,
}

pub(super) fn build(app: &mut App) {
    app.add_observer(stand).add_systems(Update, show_posed);
}

fn show_posed(
    mut commands: Commands,
    mut characters: Query<(Entity, &mut Posing, &mut Visibility)>,
    asset_server: Res<AssetServer>,
) {
    for (entity, mut posing, mut visibility) in &mut characters {
        let waiting = match &posing.clip {
            Some(clip) if !asset_server.is_loaded(clip) => true,
            Some(_) => {
                posing.frames += 1;
                posing.frames < FRAMES_TO_POSE
            }
            None => false,
        };
        if !waiting {
            *visibility = Visibility::Inherited;
            commands.entity(entity).remove::<Posing>();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stand(
    ready: On<CharacterReady>,
    mut commands: Commands,
    assembled: Query<&Assembled>,
    parts: Query<&CharacterPart>,
    children: Query<&Children>,
    mut players: Query<&mut AnimationPlayer>,
    files: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let Ok(assembled) = assembled.get(ready.entity) else {
        return;
    };
    let Ok(body) = parts.get(assembled.skeleton) else {
        return;
    };
    // The clip comes out of the file the body was spawned from, never
    // by asking for it by label (`CharacterPart::file`).
    let clip = files
        .get(&body.file)
        .and_then(|file| file.animations.get(STAND_CLIP));
    let root = children
        .iter_descendants(assembled.skeleton)
        .find(|&entity| players.contains(entity));
    let (Some(clip), Some(root)) = (clip.cloned(), root) else {
        warn!("character: {} has no pose to stand in", body.path);
        commands.entity(ready.entity).insert(Posing {
            clip: None,
            frames: 0,
        });
        return;
    };
    let (graph, node) = AnimationGraph::from_clip(clip.clone());
    commands.entity(ready.entity).insert(Posing {
        clip: Some(clip),
        frames: 0,
    });
    commands
        .entity(root)
        .insert(AnimationGraphHandle(graphs.add(graph)));
    if let Ok(mut player) = players.get_mut(root) {
        player.play(node).repeat();
    }
}
