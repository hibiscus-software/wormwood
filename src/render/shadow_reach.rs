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
//!
//! The same from the other side ("08f"): a caster that is drawn only far
//! from the camera, a plant's card, has a [`FarCaster`]. A near cascade
//! covers a few metres of ground and reaches towards the light without
//! end, so a card that stands 50 m off towards the sun is drawn into it,
//! and fills it, though its shadow falls nowhere that cascade is read. It
//! is taken out of the cascades that end before its shadow can be read.

use bevy::{
    camera::visibility::CascadesVisibleEntities,
    light::{CascadeShadowConfig, SimulationLightSystems},
    prelude::*,
};

/// The furthest from the camera, metres, that a caster's shadows are
/// seen: it is drawn only into the cascades that begin nearer.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ShadowReach(pub f32);

/// A caster that is drawn only far from the camera, on the entity that
/// stands at its foot: its shadow is read no nearer the camera than its
/// foot is, less how far the shadow can fall.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct FarCaster {
    /// Its height above its foot, metres.
    pub height: f32,
}

/// The furthest from its foot that a far caster's shadow is taken to
/// fall, metres. Under a low sun a tree's shadow is longer than this, and
/// its end is then not drawn in the near cascades until the tree's mesh
/// casts it; without the cap every card would stay in every cascade from
/// sunrise until the sun is well up.
pub const LONGEST_FALL: f32 = 40.0;

/// How far a shadow falls for each metre of its caster's height, under a
/// light that shines along `forward`: one over the tangent of the
/// light's elevation.
pub fn fall_per_metre(forward: Vec3) -> f32 {
    let down = -forward.y;
    if down <= 1e-4 {
        return f32::INFINITY;
    }
    forward.xz().length() / down
}

/// How far from the camera a cascade is read, for each metre of its far
/// bound. A bound is a depth along the view; the ground it is read on at
/// the corners of the picture is further away than that.
pub fn slant(projection: &Projection) -> Option<f32> {
    let Projection::Perspective(perspective) = projection else {
        return None;
    };
    let up = (0.5 * perspective.fov).tan();
    let across = up * perspective.aspect_ratio;
    Some((1.0 + up * up + across * across).sqrt())
}

/// Where a cascade begins to be read, metres from the camera: where the
/// one before it starts to hand over to it.
pub fn begins(config: &CascadeShadowConfig, cascade: usize) -> f32 {
    match cascade {
        0 => config.minimum_distance,
        _ => config.bounds[cascade - 1] * (1.0 - config.overlap_proportion),
    }
}

/// Takes the casters with a reach out of the cascades beyond it, and the
/// far casters out of the cascades that end before their shadows.
fn leave_cascades(
    mut lights: Query<(
        &CascadeShadowConfig,
        &mut CascadesVisibleEntities,
        Option<&GlobalTransform>,
    )>,
    casters: Query<&ShadowReach>,
    far_casters: Query<(&FarCaster, &GlobalTransform)>,
    views: Query<(&GlobalTransform, &Projection)>,
) {
    let any_far = !far_casters.is_empty();
    if casters.is_empty() && !any_far {
        return;
    }
    for (config, mut visible, light) in &mut lights {
        // Without a place the light is taken to be low: the longest fall.
        let fall = light.map_or(f32::INFINITY, |light| fall_per_metre(*light.forward()));
        // Bevy has just rewritten the lists: this is no new change.
        let visible = visible.bypass_change_detection();
        for (view, cascades) in &mut visible.entities {
            // A view that is not a camera's in perspective keeps its far
            // casters in every cascade.
            let eye = views
                .get(*view)
                .ok()
                .filter(|_| any_far)
                .and_then(|(at, projection)| Some((at.translation(), slant(projection)?)));
            for (cascade, casting) in cascades.iter_mut().enumerate() {
                let Some(bound) = config.bounds.get(cascade) else {
                    break;
                };
                let begins = begins(config, cascade);
                casting.entities.retain(|entity| {
                    if cascade > 0 && casters.get(*entity).is_ok_and(|reach| reach.0 <= begins) {
                        return false;
                    }
                    let (Some((eye, slant)), Ok((caster, at))) = (eye, far_casters.get(*entity))
                    else {
                        return true;
                    };
                    let falls = (caster.height * fall).min(LONGEST_FALL);
                    eye.distance(at.translation()) - falls <= bound * slant
                });
            }
        }
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(
        PostUpdate,
        leave_cascades.after(SimulationLightSystems::CheckLightVisibility),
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

        world.run_system_once(leave_cascades).unwrap();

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

    /// The camera of the game at 1080p: 16:9, and the slant to the
    /// corner of its picture.
    fn camera() -> Projection {
        Projection::Perspective(PerspectiveProjection {
            fov: 60.0_f32.to_radians(),
            aspect_ratio: 16.0 / 9.0,
            ..default()
        })
    }

    #[test]
    fn a_shadow_falls_by_the_lights_elevation() {
        let at = |degrees: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            fall_per_metre(Vec3::new(cos, -sin, 0.0))
        };
        assert!((at(45.0) - 1.0).abs() < 1e-4);
        assert!((at(30.0) - 3.0_f32.sqrt()).abs() < 1e-4);
        assert_eq!(at(0.0), f32::INFINITY);
        assert_eq!(at(-10.0), f32::INFINITY);
        // A cascade's bound of 8 m is read 12.4 m off at a corner.
        assert!((slant(&camera()).unwrap() - 1.546).abs() < 0.01);
    }

    /// Cards of 20 m trees on High with the sun 30 degrees up, when the
    /// shadow of each falls 34.6 m: the cascades end at 8, 21.3, 56.5 and
    /// 150 m of depth, which is 12.4, 33, 87 and 232 m from the eye.
    #[test]
    fn a_far_caster_leaves_the_cascades_that_end_before_its_shadow() {
        let mut world = World::new();
        let mut card = |distance: f32| {
            world
                .spawn((
                    FarCaster { height: 20.0 },
                    GlobalTransform::from_xyz(distance, 0.0, 0.0),
                ))
                .id()
        };
        let cards = [45.0, 60.0, 100.0, 140.0, 280.0].map(&mut card);
        // A mesh, and grass, stand where the first card does.
        let tree = world.spawn(GlobalTransform::from_xyz(45.0, 0.0, 0.0)).id();
        let grass = world.spawn(ShadowReach(16.0)).id();
        let view = world.spawn((GlobalTransform::IDENTITY, camera())).id();
        // A view that is no camera: nothing is known of where it reads.
        let other = world.spawn_empty().id();
        let mut all = cards.to_vec();
        all.extend([tree, grass]);
        let all = VisibleMeshEntities { entities: all };
        let mut visible = CascadesVisibleEntities::default();
        visible.entities.insert(view, vec![all.clone(); 4]);
        visible.entities.insert(other, vec![all; 4]);
        let sun = Transform::from_rotation(Quat::from_rotation_x(-30.0_f32.to_radians()));
        let light = world
            .spawn((config(), visible, GlobalTransform::from(sun)))
            .id();

        world.run_system_once(leave_cascades).unwrap();

        let visible = world.get::<CascadesVisibleEntities>(light).unwrap();
        let lists = |view: Entity| -> Vec<Vec<Entity>> {
            visible.entities[&view]
                .iter()
                .map(|cascade| cascade.entities.clone())
                .collect()
        };
        let seen = lists(view);
        // 45 m off, a shadow can reach 10.4 m from the eye: every cascade.
        // 60 m: 25.4 m, not the first. 100 m: 65.4 m, the last two.
        // 140 m: 105.4 m, the last. 280 m: beyond the shadows.
        assert_eq!(seen[0], [cards[0], tree, grass]);
        assert_eq!(seen[1], [cards[0], cards[1], tree, grass]);
        assert_eq!(seen[2], [cards[0], cards[1], cards[2], tree]);
        assert_eq!(seen[3], [cards[0], cards[1], cards[2], cards[3], tree]);
        // The other view keeps every card, and loses only the grass.
        let kept = lists(other);
        assert_eq!(kept[0].len(), 7);
        assert_eq!(
            kept[3],
            [cards[0], cards[1], cards[2], cards[3], cards[4], tree]
        );
    }

    /// Under a low sun the fall is capped: a card 60 m off is out of the
    /// first cascade (20 m against 12.4 m) however long its shadow.
    #[test]
    fn a_low_sun_does_not_keep_every_card_in_every_cascade() {
        let mut world = World::new();
        let card = world
            .spawn((
                FarCaster { height: 20.0 },
                GlobalTransform::from_xyz(0.0, 0.0, -60.0),
            ))
            .id();
        let view = world.spawn((GlobalTransform::IDENTITY, camera())).id();
        let all = VisibleMeshEntities {
            entities: vec![card],
        };
        let mut visible = CascadesVisibleEntities::default();
        visible.entities.insert(view, vec![all; 4]);
        let sun = Transform::from_rotation(Quat::from_rotation_x(-5.0_f32.to_radians()));
        let light = world
            .spawn((config(), visible, GlobalTransform::from(sun)))
            .id();

        world.run_system_once(leave_cascades).unwrap();

        let visible = world.get::<CascadesVisibleEntities>(light).unwrap();
        let held: Vec<usize> = visible.entities[&view]
            .iter()
            .map(|cascade| cascade.entities.len())
            .collect();
        assert_eq!(held, [0, 1, 1, 1]);
    }
}
