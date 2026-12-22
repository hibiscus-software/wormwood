/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Levels of detail. Every part comes in three; which one is drawn follows
//! the distance to the camera (`lod` in `characters.ron`), and over the
//! last stretch before a hand-over the two levels are dithered into each
//! other (Bevy's `VisibilityRange`), so nothing pops. A character loaded
//! for far away has no first level and starts at its second.
//!
//! [`CharacterLod`] on a character overrides the distance: the body the
//! camera looks out of is always at its first level, and the debug view
//! can hold any level.

use bevy::{camera::visibility::VisibilityRange, prelude::*};

use super::{AssembleSystems, Assembled, Character, CharacterLibrary, Detail, MeshNode};

/// The levels of detail a part has.
const LEVELS: u8 = 3;

/// Which level of detail a character is drawn at.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CharacterLod {
    /// By the distance to the camera.
    #[default]
    Auto,
    /// Always this level (0 is the most detailed); the nearest one the
    /// character was loaded with if it does not have it.
    Fixed(u8),
}

pub(super) fn build(app: &mut App) {
    app.add_systems(Update, apply.after(AssembleSystems));
}

/// The distances a level is drawn over. `first` is the nearest level the
/// character has.
fn range(level: u8, first: u8, library: &CharacterLibrary) -> VisibilityRange {
    let lod = library.lod;
    let hand_over = |at: f32| (at - lod.margin).max(0.0)..at;
    let start_margin = match level {
        level if level <= first => 0.0..0.0,
        1 => hand_over(lod.near),
        _ => hand_over(lod.far),
    };
    let end_margin = match level {
        0 => hand_over(lod.near),
        1 => hand_over(lod.far),
        _ => f32::INFINITY..f32::INFINITY,
    };
    VisibilityRange {
        start_margin,
        end_margin,
        use_aabb: false,
    }
}

/// A character whose levels have to be set: new, or told otherwise.
type Releveled = (
    With<Assembled>,
    Or<(Added<Assembled>, Changed<CharacterLod>)>,
);

/// Sets the levels on the primitives. (On the primitives, not the nodes:
/// a range is not inherited, and a node's own visibility is the garment's
/// to set.)
fn apply(
    mut commands: Commands,
    characters: Query<(Entity, &Character, Option<&CharacterLod>), Releveled>,
    children: Query<&Children>,
    nodes: Query<(&MeshNode, &Children)>,
    library: Res<CharacterLibrary>,
) {
    for (root, character, lod) in &characters {
        // The nearest level the character was loaded with.
        let first = match character.detail {
            Detail::Near => 0,
            Detail::Far => 1,
        };
        let fixed = match lod.copied().unwrap_or_default() {
            CharacterLod::Auto => None,
            CharacterLod::Fixed(level) => Some(level.clamp(first, LEVELS - 1)),
        };
        for entity in children.iter_descendants(root) {
            let Ok((node, primitives)) = nodes.get(entity) else {
                continue;
            };
            for &primitive in primitives {
                let mut primitive = commands.entity(primitive);
                match fixed {
                    None => {
                        primitive.insert((range(node.lod, first, &library), Visibility::Inherited));
                    }
                    Some(level) if level == node.lod => {
                        primitive
                            .remove::<VisibilityRange>()
                            .insert(Visibility::Inherited);
                    }
                    Some(_) => {
                        primitive
                            .remove::<VisibilityRange>()
                            .insert(Visibility::Hidden);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each level ends over the stretch where the next begins, which is
    /// what makes the dither a cross-fade.
    #[test]
    fn levels_hand_over_to_each_other() {
        let library = CharacterLibrary::load();
        for first in [0, 1] {
            for level in first..LEVELS - 1 {
                let here = range(level, first, &library);
                let next = range(level + 1, first, &library);
                assert_eq!(here.end_margin, next.start_margin);
            }
            assert_eq!(range(first, first, &library).start_margin, 0.0..0.0);
            assert!(
                range(LEVELS - 1, first, &library)
                    .end_margin
                    .start
                    .is_infinite()
            );
        }
    }
}
