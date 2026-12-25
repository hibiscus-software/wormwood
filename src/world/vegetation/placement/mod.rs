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
use std::ops::Range;

use bevy::{
    platform::collections::HashMap,
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};

pub use plan::{Placed, VEGETATION_SEED};

use super::{render::PlantSpawner, species::SpeciesTable};
use crate::{
    app::AppState,
    core::GrassQuality,
    physics::GameLayer,
    render::MainCamera,
    world::{
        map::{MapDef, SpawnPoint},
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
/// Most plants stood in the world in one frame.
const SPAWNS_PER_FRAME: usize = 256;
/// A cell's plants are taken away again when the camera is this much
/// further from it than the range that stood them, as a share of the
/// range and in metres: no cell comes and goes at the edge.
const KEEP: (f32, f32) = (1.1, 8.0);

/// Every plant of the world, as planned, in the order of the plan's
/// cells. Empty until the plan has been made.
#[derive(Resource, Clone, Debug, Default)]
pub struct Stand {
    pub plants: Vec<Placed>,
    /// Where each cell's plants are in `plants`, row by row.
    cells: Vec<Range<usize>>,
    /// Cells along each side of the map, and its north-west corner.
    side: i32,
    min: Vec2,
}

impl Stand {
    /// Whether the plan has been made.
    pub fn planned(&self) -> bool {
        !self.cells.is_empty()
    }

    fn cell(&self, cell: IVec2) -> &[Placed] {
        &self.plants[self.cells[(cell.y * self.side + cell.x) as usize].clone()]
    }

    /// How far a point is from a cell, over the ground.
    fn distance(&self, cell: IVec2, point: Vec2) -> f32 {
        let min = self.min + cell.as_vec2() * plan::CELL;
        point.clamp(min, min + plan::CELL).distance(point)
    }
}

/// The plants of one cell that stand in the world.
#[derive(Debug, Default)]
struct Standing {
    roots: Vec<Entity>,
    /// How many of the cell's plants have been dealt with.
    done: usize,
}

/// What a finished plan hands back.
struct Planned {
    cells: Vec<Vec<Placed>>,
    side: i32,
    min: Vec2,
    ground: GroundMap,
    image: Image,
}

/// The cells of the stand whose plants are in the world, and the plan
/// while it is being made.
#[derive(Resource, Default)]
pub struct StandCells {
    planning: Option<Task<Planned>>,
    standing: HashMap<IVec2, Standing>,
    settled: bool,
}

impl StandCells {
    /// Whether every plant that should stand round the camera does.
    pub fn settled(&self) -> bool {
        self.settled
    }
}

/// The trunk of a tree: a static collider.
#[derive(Component, Clone, Copy, Debug)]
pub struct Trunk;

pub struct PlacementPlugin;

impl Plugin for PlacementPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Stand>()
            .init_resource::<StandCells>()
            .add_systems(OnEnter(AppState::InGame), start_plan)
            .add_systems(
                Update,
                (finish_plan, keep_cells)
                    .chain()
                    .run_if(in_state(AppState::InGame)),
            );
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

/// Starts the plan of the whole map on another thread: every cell's
/// plants, and the ground map with the crowns' shade in it.
fn start_plan(
    table: Res<SpeciesTable>,
    heightmap: Res<Heightmap>,
    map: Option<Res<MapDef>>,
    ground: Res<GroundMap>,
    mut cells: ResMut<StandCells>,
) {
    let (table, heightmap, mut ground) = (table.clone(), heightmap.clone(), ground.clone());
    let map = map.map(|map| map.clone());
    cells.settled = false;
    cells.planning = Some(AsyncComputeTaskPool::get().spawn(async move {
        let _span = crate::core::profile::span("world::vegetation::placement::plan");
        let start = std::time::Instant::now();
        let seed = seed_of(map.as_ref());
        let land = land::Land::new(&heightmap, &ground, map.as_ref(), seed);
        let cells = plan::plan_cells(&land, &table, seed);
        let planned = start.elapsed();
        ground.shade(
            cells
                .iter()
                .flatten()
                .filter(|p| p.crown >= SMALLEST_SHADE)
                .map(|p| (p.xz, p.crown, shade_of(p))),
        );
        let image = ground.to_image();
        info!(
            "vegetation: {} cells planned in {:.0} ms, shade in {:.0} ms",
            cells.len(),
            planned.as_secs_f32() * 1000.0,
            (start.elapsed() - planned).as_secs_f32() * 1000.0,
        );
        Planned {
            cells,
            side: plan::cells_per_side(&land),
            min: land.min(),
            ground,
            image,
        }
    }));
}

/// Takes the finished plan: the stand, and the shaded ground map.
fn finish_plan(
    mut cells: ResMut<StandCells>,
    mut stand: ResMut<Stand>,
    mut ground: ResMut<GroundMap>,
    image: Res<GroundMapImage>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(planned) = cells.planning.as_mut().and_then(check_ready) else {
        return;
    };
    cells.planning = None;
    if let Err(err) = images.insert(image.0.id(), planned.image) {
        warn!("ground map not updated for the crowns' shade: {err}");
    }
    *ground = planned.ground;
    let mut from = 0;
    let ranges = planned
        .cells
        .iter()
        .map(|cell| {
            from += cell.len();
            from - cell.len()..from
        })
        .collect();
    *stand = Stand {
        plants: planned.cells.into_iter().flatten().collect(),
        cells: ranges,
        side: planned.side,
        min: planned.min,
    };
    let trees = stand.plants.iter().filter(|p| p.is_tree()).count();
    info!(
        "vegetation: {} plants, {trees} of them trees",
        stand.plants.len()
    );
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

/// Keeps the plants of the cells round the camera in the world: the
/// nearest cells first, a bounded number of plants a frame, and gone
/// again once the camera has clearly left. Before there is a camera the
/// spawn point stands in for it. On the generated map every cell stands.
#[expect(clippy::too_many_arguments, reason = "one pass over the cells")]
fn keep_cells(
    mut commands: Commands,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    spawn: Option<Res<SpawnPoint>>,
    stand: Res<Stand>,
    mut cells: ResMut<StandCells>,
    heightmap: Res<Heightmap>,
    map: Option<Res<MapDef>>,
    quality: Res<GrassQuality>,
    mut spawner: PlantSpawner,
    mut warned: Local<bool>,
) {
    if !stand.planned() {
        return;
    }
    let eye = match (camera.single(), spawn) {
        (Ok(camera), _) => camera.translation().xz(),
        (Err(_), Some(spawn)) => spawn.0,
        (Err(_), None) => return,
    };
    let range = if map.is_some() {
        quality.budget().stand_range
    } else {
        f32::INFINITY
    };
    let cells = cells.bypass_change_detection();

    // The cells that have left.
    let keep = range * KEEP.0 + KEEP.1;
    cells.standing.retain(|cell, standing| {
        let stays = stand.distance(*cell, eye) <= keep;
        if !stays {
            for root in standing.roots.drain(..) {
                commands.entity(root).despawn();
            }
        }
        stays
    });

    // The cells in range that have plants yet to stand, nearest first.
    let mut wanted: Vec<(f32, IVec2)> = (0..stand.side)
        .flat_map(|z| (0..stand.side).map(move |x| IVec2::new(x, z)))
        .filter_map(|cell| {
            let distance = stand.distance(cell, eye);
            let done = cells
                .standing
                .get(&cell)
                .map_or(0, |standing| standing.done);
            (distance < range && done < stand.cell(cell).len()).then_some((distance, cell))
        })
        .collect();
    wanted.sort_by(|a, b| a.0.total_cmp(&b.0));

    let (mut left, mut missing) = (SPAWNS_PER_FRAME, 0);
    for (_, cell) in &wanted {
        let standing = cells.standing.entry(*cell).or_default();
        let plants = &stand.cell(*cell)[standing.done..];
        for plant in plants.iter().take(left) {
            let at = Transform::from_xyz(
                plant.xz.x,
                heightmap.height_at(plant.xz.x, plant.xz.y),
                plant.xz.y,
            )
            .with_rotation(Quat::from_rotation_y(plant.yaw))
            .with_scale(Vec3::splat(plant.scale));
            standing.done += 1;
            left -= 1;
            let Some(root) = spawner.spawn(&mut commands, plant.species, plant.age, plant.pick, at)
            else {
                missing += 1;
                continue;
            };
            if plant.trunk >= THINNEST_TRUNK {
                add_trunk(&mut commands, root, plant.trunk / plant.scale);
            }
            standing.roots.push(root);
        }
        if left == 0 {
            break;
        }
    }
    cells.settled = wanted
        .iter()
        .all(|(_, cell)| cells.standing[cell].done == stand.cell(*cell).len());
    if missing > 0 && !*warned {
        *warned = true;
        warn!(
            "plants have no model under assets/models/vegetation; \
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
