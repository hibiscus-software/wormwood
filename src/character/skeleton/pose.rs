/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The standing pose. The skeleton rests in an A-pose (arms out); the
//! converter puts a still `stand` clip (arms at the sides, fingers at
//! ease) into every body file, and a character holds it from the moment
//! it is put together. Stage 11's animation takes its place.

use bevy::{gltf::GltfAssetLabel, prelude::*};

use crate::character::model::{Assembled, CharacterPart, CharacterReady};

/// The clip in a body file that holds the standing pose.
const STAND_CLIP: usize = 0;

pub(super) fn build(app: &mut App) {
    app.add_observer(stand);
}

#[allow(clippy::too_many_arguments)]
fn stand(
    ready: On<CharacterReady>,
    mut commands: Commands,
    assembled: Query<&Assembled>,
    parts: Query<&CharacterPart>,
    children: Query<&Children>,
    mut players: Query<&mut AnimationPlayer>,
    asset_server: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let Ok(assembled) = assembled.get(ready.entity) else {
        return;
    };
    let Ok(body) = parts.get(assembled.skeleton) else {
        return;
    };
    let Some(root) = children
        .iter_descendants(assembled.skeleton)
        .find(|&entity| players.contains(entity))
    else {
        warn!("character: {} has no pose to stand in", body.path);
        return;
    };
    let clip =
        asset_server.load(GltfAssetLabel::Animation(STAND_CLIP).from_asset(body.path.clone()));
    let (graph, node) = AnimationGraph::from_clip(clip);
    commands
        .entity(root)
        .insert(AnimationGraphHandle(graphs.add(graph)));
    if let Ok(mut player) = players.get_mut(root) {
        player.play(node).repeat();
    }
}
