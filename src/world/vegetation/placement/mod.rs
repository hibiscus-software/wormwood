/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where the plants stand: forest, copses, shelterbelts, alder and willow
//! on wet ground, lone trees, and the weeds and saplings between. The whole
//! stand follows from one seed (`plan`), over the lay of the land (`land`).
//!
//! On entering the game the stand is planned, the grass is thinned under
//! the crowns (through the ground map, which the ground and the grass both
//! read), and every plant is spawned with its levels of detail and, for
//! trees, a trunk the player cannot walk through.

mod land;
mod plan;

use avian3d::prelude::*;
use bevy::prelude::*;

pub use plan::{Placed, VEGETATION_SEED};

use super::{render::PlantSpawner, species::SpeciesTable};
use crate::{
    app::AppState,
    physics::GameLayer,
    world::{
        map::MapDef,
        terrain::{
            Heightmap,
            ground::{GroundMap, GroundMapImage},
        },
    },
};

/// Height of a trunk's collider, metres: more than the player can jump.
const TRUNK_HEIGHT: f32 = 4.0;
/// Trunks thinner than this (saplings, shrubs, weeds) do not stop the
/// player, metres.
const THINNEST_TRUNK: f32 = 0.05;
/// Crowns smaller than this leave the grass alone, metres.
const SMALLEST_SHADE: f32 = 0.9;

/// Every plant of the world, as planned.
#[derive(Resource, Clone, Debug, Default)]
pub struct Stand {
    pub plants: Vec<Placed>,
}

/// The trunk of a tree: a static collider.
#[derive(Component, Clone, Copy, Debug)]
pub struct Trunk;

pub struct PlacementPlugin;

impl Plugin for PlacementPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Stand>()
            .add_systems(OnEnter(AppState::InGame), (plan_stand, spawn_stand).chain());
    }
}

/// The seed of a map's plants: the generated map's own, or one made of
/// that and the seed of a map made from data.
pub fn seed_of(map: Option<&MapDef>) -> u32 {
    map.map_or(VEGETATION_SEED, |map| VEGETATION_SEED ^ map.seed)
}

/// Share of the grass a crown takes at its middle. Pine lets the most
/// light through; nothing much grows under hazel or a closed broadleaf
/// crown.
fn shade_of(plant: &Placed) -> f32 {
    match plant.species {
        "scots_pine" => 0.55,
        "silver_birch" | "aspen" => 0.7,
        "hazel" => 0.8,
        _ => 0.85,
    }
}

fn plan_stand(
    table: Res<SpeciesTable>,
    mut stand: ResMut<Stand>,
    heightmap: Res<Heightmap>,
    map: Option<Res<MapDef>>,
    mut ground: ResMut<GroundMap>,
    image: Res<GroundMapImage>,
    mut images: ResMut<Assets<Image>>,
) {
    let _span = crate::core::profile::span("world::vegetation::placement::plan_stand");
    let seed = seed_of(map.as_deref());
    let plants = plan::plan(
        &land::Land::new(&heightmap, &ground, map.as_deref(), seed),
        &table,
        seed,
    );
    ground.shade(
        plants
            .iter()
            .filter(|p| p.crown >= SMALLEST_SHADE)
            .map(|p| (p.xz, p.crown, shade_of(p))),
    );
    if let Err(err) = images.insert(image.0.id(), ground.to_image()) {
        warn!("ground map not updated for the crowns' shade: {err}");
    }
    stand.plants = plants;
}

/// Gives a plant's root a trunk the player cannot walk through. `radius`
/// is in the root's own units: its scale applies to the collider too.
fn add_trunk(commands: &mut Commands, root: Entity, radius: f32) {
    commands.entity(root).insert(RigidBody::Static).with_child((
        Trunk,
        Collider::cylinder(radius, TRUNK_HEIGHT),
        GameLayer::terrain(),
        // Sunk a little, so it meets the ground on a slope.
        Transform::from_xyz(0.0, 0.5 * TRUNK_HEIGHT - 0.3, 0.0),
    ));
}

fn spawn_stand(
    mut commands: Commands,
    stand: Res<Stand>,
    heightmap: Res<Heightmap>,
    mut spawner: PlantSpawner,
) {
    let _span = crate::core::profile::span("world::vegetation::placement::spawn_stand");
    let mut missing = 0;
    for plant in &stand.plants {
        let at = Transform::from_xyz(
            plant.xz.x,
            heightmap.height_at(plant.xz.x, plant.xz.y),
            plant.xz.y,
        )
        .with_rotation(Quat::from_rotation_y(plant.yaw))
        .with_scale(Vec3::splat(plant.scale));
        let Some(root) = spawner.spawn(&mut commands, plant.species, plant.age, plant.pick, at)
        else {
            missing += 1;
            continue;
        };
        if plant.trunk >= THINNEST_TRUNK {
            add_trunk(&mut commands, root, plant.trunk / plant.scale);
        }
    }
    let trees = stand.plants.iter().filter(|p| p.is_tree()).count();
    info!(
        "vegetation: {} plants, {trees} of them trees",
        stand.plants.len()
    );
    if missing > 0 {
        warn!(
            "{missing} plants have no model under assets/models/vegetation; \
             build them with `cargo run -p gen_trees --release`"
        );
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    /// A ray at chest height stops at the bark of a scaled, turned tree.
    #[test]
    fn a_trunk_stops_a_ray() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            bevy::world_serialization::WorldSerializationPlugin,
            PhysicsPlugins::default(),
        ));
        app.finish();
        app.cleanup();
        let (scale, radius) = (1.1, 0.2);
        let at = Transform::from_xyz(10.0, 5.0, -4.0)
            .with_rotation(Quat::from_rotation_y(1.0))
            .with_scale(Vec3::splat(scale));
        let root = app.world_mut().spawn((at, Visibility::default())).id();
        app.world_mut()
            .run_system_once(move |mut commands: Commands| add_trunk(&mut commands, root, radius))
            .unwrap();
        for _ in 0..3 {
            app.update();
        }
        let hit = app
            .world_mut()
            .run_system_once(|query: SpatialQuery| {
                query.cast_ray(
                    Vec3::new(0.0, 6.2, -4.0),
                    Dir3::X,
                    50.0,
                    true,
                    &SpatialQueryFilter::from_mask(GameLayer::player_query_mask()),
                )
            })
            .unwrap()
            .expect("the ray meets the trunk");
        let bark = 10.0 - radius * scale;
        assert!(
            (hit.distance - bark).abs() < 0.02,
            "hit at {}",
            hit.distance
        );
    }
}
