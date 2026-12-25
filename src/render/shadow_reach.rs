/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Casters whose shadows are seen only near the camera, kept out of the
//! sun's far cascades (docs/decisions/0018-performance.md, "08c").
//!
//! A cascade's map is a square as wide as its slice of the view is long,
//! so every far cascade also covers the ground round the camera, and Bevy
//! draws into it every caster that stands there. Its shadows there are
//! never read: a cascade is read only from where the one before it starts
//! to hand over. A caster with a [`ShadowReach`] is taken out of the
//! cascades that begin beyond its reach, after Bevy has listed each
//! cascade's casters (`check_dir_light_mesh_visibility` in `bevy_light`)
//! and before the lists go to the renderer. It costs those cascades
//! nothing, where collapsing its triangles in the vertex shader still
//! cost most of what drawing them did.

use bevy::{
    camera::visibility::CascadesVisibleEntities,
    light::{CascadeShadowConfig, SimulationLightSystems},
    prelude::*,
};

/// The furthest from the camera, metres, that a caster's shadows are
/// seen: it is drawn only into the cascades that begin nearer.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ShadowReach(pub f32);

/// Where a cascade begins to be read, metres from the camera: where the
/// one before it starts to hand over to it.
pub fn begins(config: &CascadeShadowConfig, cascade: usize) -> f32 {
    match cascade {
        0 => config.minimum_distance,
        _ => config.bounds[cascade - 1] * (1.0 - config.overlap_proportion),
    }
}

/// Takes the casters with a reach out of the cascades beyond it.
fn leave_far_cascades(
    mut lights: Query<(&CascadeShadowConfig, &mut CascadesVisibleEntities)>,
    casters: Query<&ShadowReach>,
) {
    if casters.is_empty() {
        return;
    }
    for (config, mut visible) in &mut lights {
        // Bevy has just rewritten the lists: this is no new change.
        let visible = visible.bypass_change_detection();
        for cascades in visible.entities.values_mut() {
            for (cascade, casting) in cascades.iter_mut().enumerate().skip(1) {
                if cascade > config.bounds.len() {
                    break;
                }
                let begins = begins(config, cascade);
                casting
                    .entities
                    .retain(|entity| casters.get(*entity).map_or(true, |reach| reach.0 > begins));
            }
        }
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(
        PostUpdate,
        leave_far_cascades.after(SimulationLightSystems::CheckLightVisibility),
    );
}

#[cfg(test)]
mod tests {
    use bevy::{
        camera::visibility::VisibleMeshEntities, ecs::system::RunSystemOnce,
        light::CascadeShadowConfigBuilder,
    };

    use super::*;

    /// The High tier's cascades: four, to 150 m, the first to 8 m.
    fn config() -> CascadeShadowConfig {
        CascadeShadowConfigBuilder {
            num_cascades: 4,
            minimum_distance: 0.1,
            maximum_distance: 150.0,
            first_cascade_far_bound: 8.0,
            overlap_proportion: 0.2,
        }
        .build()
    }

    #[test]
    fn a_cascade_begins_where_the_one_before_hands_over() {
        let config = config();
        let begin: Vec<f32> = (0..4).map(|cascade| begins(&config, cascade)).collect();
        assert_eq!(begin[0], 0.1);
        assert!((begin[1] - 6.4).abs() < 1e-3, "{begin:?}");
        assert!((begin[2] - 17.0).abs() < 0.1, "{begin:?}");
        assert!((begin[3] - 45.2).abs() < 0.1, "{begin:?}");
    }

    /// Grass that casts within 16 m stays in the first two cascades; a
    /// caster without a reach stays in all four.
    #[test]
    fn a_caster_leaves_the_cascades_beyond_its_reach() {
        let mut world = World::new();
        let grass = world.spawn(ShadowReach(16.0)).id();
        let near = world.spawn(ShadowReach(5.0)).id();
        let tree = world.spawn_empty().id();
        let view = world.spawn_empty().id();
        let all = VisibleMeshEntities {
            entities: vec![grass, near, tree],
        };
        let mut visible = CascadesVisibleEntities::default();
        visible.entities.insert(view, vec![all; 4]);
        let light = world.spawn((config(), visible)).id();

        world.run_system_once(leave_far_cascades).unwrap();

        let visible = world.get::<CascadesVisibleEntities>(light).unwrap();
        let cascades: Vec<&[Entity]> = visible.entities[&view]
            .iter()
            .map(|cascade| cascade.entities.as_slice())
            .collect();
        // The first cascade keeps everything, whatever the reach.
        assert_eq!(cascades[0], [grass, near, tree]);
        assert_eq!(cascades[1], [grass, tree]);
        assert_eq!(cascades[2], [tree]);
        assert_eq!(cascades[3], [tree]);
    }
}
