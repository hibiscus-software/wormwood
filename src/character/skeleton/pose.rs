/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Nobody is seen with their arms out. The skeleton rests in an A-pose; a
//! character is loaded hidden and is shown here once its animation
//! (`character::animation`) has had the frames it needs to reach the
//! joints.

use bevy::prelude::*;

use crate::character::{animation::AnimationRig, model::CharacterReady};

/// Frames from the joints being bound to their being posed: the weights
/// are set on one, the pose applied on the next, and one to spare.
const FRAMES_TO_POSE: u8 = 3;

/// A character that is put together but not shown yet: it waits for its
/// pose.
#[derive(Component, Clone, Debug, Default)]
struct Posing {
    frames: u8,
}

pub(super) fn build(app: &mut App) {
    app.add_observer(wait).add_systems(Update, show_posed);
}

fn wait(ready: On<CharacterReady>, mut commands: Commands) {
    commands.entity(ready.entity).insert(Posing::default());
}

fn show_posed(
    mut commands: Commands,
    mut characters: Query<(Entity, &mut Posing, &mut Visibility), With<AnimationRig>>,
) {
    for (entity, mut posing, mut visibility) in &mut characters {
        posing.frames += 1;
        if posing.frames >= FRAMES_TO_POSE {
            *visibility = Visibility::Inherited;
            commands.entity(entity).remove::<Posing>();
        }
    }
}
