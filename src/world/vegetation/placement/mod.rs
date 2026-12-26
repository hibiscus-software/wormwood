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
//!
//! On a map made from data only the plants of the cells round the camera
//! stand. The trees of every other cell are drawn as one mesh of cards,
//! the far wood (`render::far`), made with the plan and shown exactly
//! while the cell's plants are not all stood.

mod foot;
mod land;
mod plan;

use avian3d::prelude::*;
use std::ops::Range;

use bevy::{
    camera::{primitives::Aabb, visibility::NoAutoAabb},
    light::{NotShadowCaster, TransmittedShadowReceiver},
    platform::collections::HashMap,
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};

pub use foot::foot;
pub use plan::{Placed, VEGETATION_SEED};

use super::{
    render::{FarLayers, FarWood, PlantSpawner, far_cards, far_mesh, far_shortest},
    species::SpeciesTable,
};
use crate::{
    app::AppState,
    core::GrassQuality,
    physics::{GameLayer, MadeOf, Material},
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
    /// The far wood of each cell that has any, in the cells' order. Empty
    /// on the generated map, where every plant stands.
    far: Vec<Option<(Mesh, Aabb)>>,
}

/// The far wood of one cell of the stand.
#[derive(Component, Clone, Copy, Debug)]
pub struct FarCell;

/// The cells of the stand whose plants are in the world, and the plan
/// while it is being made.
#[derive(Resource, Default)]
pub struct StandCells {
    planning: Option<Task<Planned>>,
    standing: HashMap<IVec2, Standing>,
    /// The far wood of the cells that have any.
    far: HashMap<IVec2, Entity>,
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
                (finish_plan, keep_cells, show_far)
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
    layers: Res<FarLayers>,
    quality: Res<GrassQuality>,
    mut cells: ResMut<StandCells>,
) {
    let (table, heightmap, mut ground) = (table.clone(), heightmap.clone(), ground.clone());
    let map = map.map(|map| map.clone());
    let layers = layers.clone();
    let shortest = far_shortest(quality.budget().stand_range);
    cells.settled = false;
    cells.planning = Some(AsyncComputeTaskPool::get().spawn(async move {
        let _span = crate::core::profile::span("world::vegetation::placement::plan");
        let start = std::time::Instant::now();
        let seed = seed_of(map.as_ref());
        let land = land::Land::new(&heightmap, &ground, map.as_ref(), seed);
        let cells = plan::plan_cells(&land, &table, seed);
        let planned = start.elapsed();
        // The plants on edges too steep to stand on (handoff 08f).
        let (short, worst) = foot::report_short(&heightmap, &table, cells.iter().flatten());
        if short > 0 {
            let worst: Vec<String> = worst
                .iter()
                .map(|(plant, by)| {
                    format!(
                        "{} {} at {:.0}, {:.0} by {by:.2} m",
                        plant.species, plant.age, plant.xz.x, plant.xz.y
                    )
                })
                .collect();
            info!(
                "vegetation: {short} plants would stand more than {} m under the ground at \
                 their middles and stop there; the worst: {}",
                foot::DEEPEST,
                worst.join("; ")
            );
        }
        ground.shade(
            cells
                .iter()
                .flatten()
                .filter(|p| p.crown >= SMALLEST_SHADE)
                .map(|p| (p.xz, p.crown, shade_of(p))),
        );
        let image = ground.to_image();
        let shaded = start.elapsed();
        let side = plan::cells_per_side(&land);
        // Only a map made from data leaves plants unstood.
        let far: Vec<Option<(Mesh, Aabb)>> = if map.is_some() {
            cells
                .iter()
                .enumerate()
                .map(|(i, plants)| {
                    let cards = far_cards(plants, &table, &layers, &heightmap, shortest);
                    far_mesh(&cards, far_origin(land.min(), side, i))
                })
                .collect()
        } else {
            Vec::new()
        };
        info!(
            "vegetation: {} cells planned in {:.0} ms, shade in {:.0} ms, far wood in {:.0} ms \
             ({} cells, plants from {shortest:.2} m)",
            cells.len(),
            planned.as_secs_f32() * 1000.0,
            (shaded - planned).as_secs_f32() * 1000.0,
            (start.elapsed() - shaded).as_secs_f32() * 1000.0,
            far.iter().flatten().count(),
        );
        Planned {
            cells,
            side,
            min: land.min(),
            ground,
            image,
            far,
        }
    }));
}

/// Where the far wood of the `index`th cell is spawned: the cell's
/// north-west corner, at height 0.
fn far_origin(min: Vec2, side: i32, index: usize) -> Vec3 {
    let cell = IVec2::new(index as i32 % side, index as i32 / side);
    let corner = min + cell.as_vec2() * plan::CELL;
    Vec3::new(corner.x, 0.0, corner.y)
}

/// Takes the finished plan: the stand, the shaded ground map and the far
/// wood of every cell.
#[expect(clippy::too_many_arguments, reason = "everything the plan hands back")]
fn finish_plan(
    mut commands: Commands,
    mut cells: ResMut<StandCells>,
    mut stand: ResMut<Stand>,
    mut ground: ResMut<GroundMap>,
    image: Res<GroundMapImage>,
    wood: Option<Res<FarWood>>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(planned) = cells.planning.as_mut().and_then(check_ready) else {
        return;
    };
    cells.planning = None;
    // The far wood of an earlier plan goes; this plan's takes its place.
    for (_, entity) in cells.far.drain() {
        commands.entity(entity).despawn();
    }
    if let Some(wood) = wood {
        let mut cards = 0;
        for (i, far) in planned.far.into_iter().enumerate() {
            let Some((mesh, aabb)) = far else {
                continue;
            };
            cards += mesh.count_vertices() / 4;
            let entity = commands
                .spawn((
                    Name::new("far wood"),
                    FarCell,
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(wood.material.clone()),
                    Transform::from_translation(far_origin(planned.min, planned.side, i)),
                    Visibility::Visible,
                    aabb,
                    NoAutoAabb,
                    // Far cards never cast shadows, on any tier.
                    NotShadowCaster,
                    TransmittedShadowReceiver,
                ))
                .id();
            let cell = IVec2::new(i as i32 % planned.side, i as i32 / planned.side);
            cells.far.insert(cell, entity);
        }
        info!(
            "vegetation: far wood of {cards} cards in {} cells",
            cells.far.len()
        );
    }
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
        MadeOf(Material::ThickWood),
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
    table: Res<SpeciesTable>,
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
                foot(&heightmap, &table, plant).height,
                plant.xz.y,
            )
            .with_rotation(Quat::from_rotation_y(plant.yaw))
            .with_scale(Vec3::splat(plant.scale));
            standing.done += 1;
            left -= 1;
            // The reed is the tall grass of the meadow pack now, stood by
            // the grass's tufts in the same beds (decision 0044). The plan
            // keeps its reed for what else asks where it grows.
            if plant.species == "common_reed" {
                continue;
            }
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
    // A cell the frame's share ran out before has no entry yet.
    cells.settled = wanted.iter().all(|(_, cell)| {
        cells
            .standing
            .get(cell)
            .is_some_and(|standing| standing.done == stand.cell(*cell).len())
    });
    if missing > 0 && !*warned {
        *warned = true;
        warn!(
            "plants have no model under assets/models/vegetation; \
             build them with `cargo run -p gen_trees --release`"
        );
    }
}

/// Shows the far wood of each cell exactly while the cell's plants are
/// not all stood: hidden the frame the last of them stands and can show
/// its own card, back the frame they are taken away.
fn show_far(
    cells: Res<StandCells>,
    stand: Res<Stand>,
    wood: Option<Res<FarWood>>,
    spawner: PlantSpawner,
    mut far: Query<&mut Visibility, With<FarCell>>,
) {
    if cells.far.is_empty() || !stand.planned() {
        return;
    }
    let usable = wood.is_some_and(|wood| wood.usable());
    // Asked only when a cell wants to hide: it is the same for all.
    let mut cards_ready = None;
    for (cell, entity) in &cells.far {
        let stood = cells
            .standing
            .get(cell)
            .is_some_and(|standing| standing.done == stand.cell(*cell).len());
        let hidden =
            !usable || (stood && *cards_ready.get_or_insert_with(|| spawner.cards_ready()));
        let wanted = if hidden {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        if let Ok(mut visibility) = far.get_mut(*entity)
            && *visibility != wanted
        {
            *visibility = wanted;
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::{ecs::system::RunSystemOnce, mesh::VertexAttributeValues};

    use super::*;
    use crate::world::{
        map::tests::slice01,
        terrain::ground::tests::slice01_ground,
        vegetation::{
            render::{Extent, ImpostorIndex},
            species,
        },
    };

    /// The far wood of a cell of the slice's forest has one card for each
    /// of the cell's plants that is tall enough and has an impostor, at
    /// that plant's foot.
    #[test]
    fn far_wood_has_a_card_for_each_tall_plant_of_its_cell() {
        let (map, heightmap) = slice01();
        let seed = seed_of(Some(map));
        let land = land::Land::new(heightmap, slice01_ground(), Some(map), seed);
        let table = species::load();
        // Every grown plant has an impostor here; the game reads the list.
        let extent = Extent {
            half_width: 3.0,
            bottom: -0.5,
            top: 20.0,
        };
        let index = ImpostorIndex {
            views: 8,
            columns: 4,
            plants: table
                .0
                .iter()
                .flat_map(|species| {
                    species.ages.iter().flat_map(move |age| {
                        (0..age.variants)
                            .map(move |v| format!("{}_{}_{v:02}", species.name, age.name))
                    })
                })
                .map(|stem| (stem, extent))
                .collect(),
        };
        let layers = FarLayers::of(&index);
        let side = plan::cells_per_side(&land);
        // In the pine forest of the north-west corner.
        let cell = IVec2::new(2, 1);
        let plants = plan::plan_cell(&land, &table, seed, cell);
        // A cut that divides this cell: the understory is left out.
        let shortest = 8.0;
        let tall: Vec<&Placed> = plants.iter().filter(|p| p.height >= shortest).collect();
        assert!(tall.len() > 20, "{} tall plants", tall.len());
        assert!(tall.len() < plants.len(), "nothing was cut");

        let cards = far_cards(&plants, &table, &layers, heightmap, shortest);
        assert_eq!(cards.len(), tall.len());
        let origin = far_origin(land.min(), side, (cell.y * side + cell.x) as usize);
        let corner = land.min();
        assert_eq!(origin, Vec3::new(corner.x + 128.0, 0.0, corner.y + 64.0));
        let (mesh, aabb) = far_mesh(&cards, origin).expect("a cell of forest has cards");
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        assert_eq!(positions.len(), 4 * tall.len());
        for (i, plant) in tall.iter().enumerate() {
            let foot = Vec3::new(
                plant.xz.x,
                foot(heightmap, &table, plant).height,
                plant.xz.y,
            );
            for corner in 0..4 {
                let at = Vec3::from(positions[4 * i + corner]) + origin;
                assert!(at.distance(foot) < 1e-3, "plant {i}: {at} for {foot}");
            }
            // The foot is inside the cell and the bounds.
            let local = foot - origin;
            assert!((0.0..=plan::CELL).contains(&local.x) && (0.0..=plan::CELL).contains(&local.z));
            assert!(local.cmpge(Vec3::from(aabb.min())).all());
            assert!(local.cmple(Vec3::from(aabb.max())).all());
        }
    }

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
