/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A character in the weather. Light needs nothing from here: the sun and
//! moon with their cloud shadow maps, the sky's image-based light and the
//! lightning's spot light all reach a character through Bevy's own
//! lighting, which its materials use, and the fog is laid over it by depth
//! like over everything else. Rain does need telling: every mesh of a
//! character keeps the rain off what is under it
//! (`weather::precipitation::occlusion`), so no streak falls through a
//! body and no splash lands between its feet.

use bevy::prelude::*;

use super::{CharacterReady, MeshNode};
use crate::weather::precipitation::occlusion::RainCover;

pub(super) fn build(app: &mut App) {
    app.add_observer(keep_rain_off);
}

/// Marks the primitives: cover is told by the entity that holds a mesh.
fn keep_rain_off(
    ready: On<CharacterReady>,
    mut commands: Commands,
    children: Query<&Children>,
    nodes: Query<&Children, With<MeshNode>>,
) {
    for entity in children.iter_descendants(ready.entity) {
        let Ok(primitives) = nodes.get(entity) else {
            continue;
        };
        for &primitive in primitives {
            commands.entity(primitive).insert(RainCover);
        }
    }
}
