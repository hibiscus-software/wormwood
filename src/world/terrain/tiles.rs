/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The ground's collision on a map from data: a fixed pool of small
//! heightfield tiles that stand round whatever needs ground to collide
//! with, in place of one heightfield over the whole map (which a 10 km
//! map could not have: handoff M5, decision 0049).
//!
//! A tile is one cell of the terrain's own 64 m grid: 65 x 65 samples,
//! the outer ones shared with its neighbours, so two tiles meet on the
//! same heights. Tiles stand round every [`CollisionObserver`] and round
//! every loose body that is awake. When those move, the tiles that have
//! left everybody's reach are filled again (on the async compute pool)
//! for the cells that have come into it; the others are not touched.
//!
//! A body is never awake over ground that has no tile. A dynamic body
//! whose ground is not standing is taken out of the simulation where it
//! is ([`HeldForGround`]) and put back, with the velocity it had, when
//! its ground stands again.
//!
//! The physics engine's ray and shape casts therefore know the ground
//! only near the observers. A ray that may go further asks the height
//! data: [`Heightmap::cast_ray`].

use avian3d::prelude::*;
use bevy::{
    platform::collections::HashMap,
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, futures::check_ready},
};

use super::{CHUNK_CELLS, TerrainCollider, heightmap::Heightmap};
use crate::{physics::GameLayer, world::map::SpawnPoint};

/// Tiles in the pool. It never grows: when more are asked for than there
/// are, the observers first in line get theirs and a body left without
/// ground is held. 48 tiles are four for the player, four for a camera,
/// four each for eight vehicles on the move and eight for loose things.
pub const POOL: usize = 48;

/// How far round a loose body that is awake (a dropped item, a crate) the
/// ground stands, metres: nothing loose is fast for long.
const LOOSE_REACH: f32 = 8.0;
/// A body is held unless every cell within this distance of its origin
/// stands, metres: half the length of the longest vehicle and a little.
const BODY_REACH: f32 = 4.0;
/// A body held while it was moving faster than this (m/s, or rad/s) goes
/// on asking for its ground; one that was at rest waits for someone to
/// come.
const MOVING: f32 = 0.5;

/// Something the ground's collision has to stand round, out to `reach`
/// metres from it (a square of that half side, in whole tiles).
///
/// The reach is the fastest it moves times the time a tile takes to stand
/// (a quarter of a second allowed: the tile is built in well under a
/// millisecond, and is there one to three frames after it is asked for),
/// plus what its own casts reach and a margin.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct CollisionObserver {
    pub reach: f32,
    /// Whether it counts while its rigid body sleeps or is out of the
    /// simulation. The player does: a player in a seat is still there.
    pub always: bool,
}

impl CollisionObserver {
    /// The player: a sprint is 7 m/s (2 m in the quarter second), the
    /// casts of the stance, the lean and the hands reach 5 m, and the
    /// rest is margin.
    pub const PLAYER: Self = Self {
        reach: 24.0,
        always: true,
    };
    /// A vehicle, while it is awake: 40 m/s downhill is 10 m in the
    /// quarter second, half a truck is 4 m, the camera round it another
    /// 8 m.
    pub const VEHICLE: Self = Self {
        reach: 32.0,
        always: false,
    };
    /// A camera that asks for ground to collide with (a debug camera on
    /// its own): as the player.
    #[allow(dead_code, reason = "for a debug camera that wants collision")]
    pub const CAMERA: Self = Self::PLAYER;
}

/// A dynamic body taken out of the simulation because the ground under it
/// does not stand: the velocity it had, given back when it does.
#[derive(Component, Clone, Copy, Debug)]
pub struct HeldForGround {
    linear: Vec3,
    angular: Vec3,
}

impl HeldForGround {
    fn moving(&self) -> bool {
        self.linear.length() > MOVING || self.angular.length() > MOVING
    }
}

/// One tile of the pool.
#[derive(Component, Debug)]
struct TerrainTile;

enum Slot {
    Free,
    /// Being filled for a cell.
    Building(IVec2, Task<Collider>),
    Standing(IVec2),
}

impl Slot {
    fn cell(&self) -> Option<IVec2> {
        match self {
            Self::Free => None,
            Self::Building(cell, _) | Self::Standing(cell) => Some(*cell),
        }
    }
}

/// The pool: which cell each tile stands on.
#[derive(Resource)]
pub struct TerrainTiles {
    /// The map's -X, -Z corner, the edge of a cell in metres, and cells a
    /// side.
    origin: Vec2,
    cell: f32,
    cells: i32,
    tiles: Vec<(Entity, Slot)>,
    by_cell: HashMap<IVec2, usize>,
    /// Set once the pool has been asked for more than it has.
    short: bool,
}

impl TerrainTiles {
    /// The cell a place is in; it may lie off the map.
    fn cell_at(&self, xz: Vec2) -> IVec2 {
        ((xz - self.origin) / self.cell).floor().as_ivec2()
    }

    /// The cells of the map within `reach` of a place (a square).
    fn cells_round(&self, xz: Vec2, reach: f32) -> impl Iterator<Item = IVec2> + use<> {
        let low = self.cell_at(xz - reach).max(IVec2::ZERO);
        let high = self.cell_at(xz + reach).min(IVec2::splat(self.cells - 1));
        (low.y..=high.y).flat_map(move |row| (low.x..=high.x).map(move |col| IVec2::new(col, row)))
    }

    fn stands(&self, cell: IVec2) -> bool {
        self.by_cell
            .get(&cell)
            .is_some_and(|slot| matches!(self.tiles[*slot].1, Slot::Standing(_)))
    }

    /// Whether the ground stands everywhere within `reach` of a place.
    /// Off the map there is no ground to wait for.
    pub fn stand_round(&self, xz: Vec2, reach: f32) -> bool {
        self.cells_round(xz, reach).all(|cell| self.stands(cell))
    }

    /// Whether every tile that has been asked for stands.
    pub fn settled(&self) -> bool {
        self.tiles
            .iter()
            .all(|(_, slot)| !matches!(slot, Slot::Building(..)))
    }

    /// How many tiles stand or are being filled.
    #[cfg(test)]
    fn in_use(&self) -> usize {
        self.by_cell.len()
    }
}

/// The heightfield of one cell of the grid: its 65 x 65 samples.
pub fn tile_collider(heightmap: &Heightmap, cell: IVec2) -> Collider {
    let (col0, row0) = (cell.x as usize * CHUNK_CELLS, cell.y as usize * CHUNK_CELLS);
    // Outer index along X, inner along Z (see `heightfield_collider`).
    let heights: Vec<Vec<f32>> = (0..=CHUNK_CELLS)
        .map(|col| {
            (0..=CHUNK_CELLS)
                .map(|row| heightmap.sample(col0 + col, row0 + row))
                .collect()
        })
        .collect();
    let size = CHUNK_CELLS as f32 * heightmap.spacing();
    Collider::heightfield(heights, Vec3::new(size, 1.0, size))
}

/// Spawns the pool for a map: every tile free.
pub(crate) fn spawn(commands: &mut Commands, heightmap: &Heightmap) {
    let tiles = (0..POOL)
        .map(|index| {
            let entity = commands
                .spawn((
                    TerrainTile,
                    TerrainCollider,
                    Name::new(format!("Terrain tile {index}")),
                    RigidBody::Static,
                    GameLayer::terrain(),
                    Transform::default(),
                ))
                .id();
            (entity, Slot::Free)
        })
        .collect();
    commands.insert_resource(TerrainTiles {
        origin: heightmap.origin(),
        cell: CHUNK_CELLS as f32 * heightmap.spacing(),
        cells: ((heightmap.side() - 1) / CHUNK_CELLS) as i32,
        tiles,
        by_cell: HashMap::default(),
        short: false,
    });
}

type Observers<'w, 's> = Query<
    'w,
    's,
    (
        &'static GlobalTransform,
        &'static CollisionObserver,
        Option<&'static Position>,
        Has<RigidBody>,
        Has<Sleeping>,
        Has<RigidBodyDisabled>,
        Option<&'static HeldForGround>,
    ),
>;

type LooseBodies<'w, 's> = Query<
    'w,
    's,
    (
        &'static Position,
        &'static RigidBody,
        Has<Sleeping>,
        Has<RigidBodyDisabled>,
        Option<&'static HeldForGround>,
    ),
    Without<CollisionObserver>,
>;

/// Moves the tiles to where they are wanted: frees the ones nobody
/// reaches any more, starts filling free ones for the cells that have
/// come into reach, and stands the ones that have been filled.
fn place_tiles(
    mut commands: Commands,
    mut tiles: ResMut<TerrainTiles>,
    heightmap: Res<Heightmap>,
    spawn: Option<Res<SpawnPoint>>,
    observers: Observers,
    loose: LooseBodies,
) {
    // Who needs ground, first in line first: the observers that always
    // count, the bodies on the move, then loose things.
    let mut round: Vec<(Vec2, f32, u8)> = Vec::new();
    for (place, observer, position, body, asleep, disabled, held) in &observers {
        let awake = !body || (!asleep && !disabled) || held.is_some_and(HeldForGround::moving);
        if observer.always || awake {
            let at = position.map_or(place.translation(), |position| position.0);
            round.push((at.xz(), observer.reach, u8::from(!observer.always)));
        }
    }
    // Before anybody is there, the ground the player will start on.
    if round.is_empty()
        && let Some(spawn) = spawn
    {
        round.push((spawn.0, CollisionObserver::PLAYER.reach, 0));
    }
    for (position, body, asleep, disabled, held) in &loose {
        let awake = (!asleep && !disabled) || held.is_some_and(HeldForGround::moving);
        if *body == RigidBody::Dynamic && awake {
            round.push((position.xz(), LOOSE_REACH, 2));
        }
    }
    round.sort_by_key(|(.., rank)| *rank);

    let mut wanted: Vec<IVec2> = Vec::new();
    for (xz, reach, _) in round {
        for cell in tiles.cells_round(xz, reach) {
            if !wanted.contains(&cell) {
                wanted.push(cell);
            }
        }
    }
    if wanted.len() > POOL && !tiles.short {
        tiles.short = true;
        warn!(
            "terrain tiles: {} wanted and {POOL} in the pool; bodies without ground are held",
            wanted.len()
        );
    }
    wanted.truncate(POOL);

    let tiles = &mut *tiles;
    // Tiles nobody reaches any more are free again.
    for (entity, slot) in &mut tiles.tiles {
        if let Some(cell) = slot.cell()
            && !wanted.contains(&cell)
        {
            if matches!(slot, Slot::Standing(_)) {
                commands.entity(*entity).remove::<Collider>();
            }
            *slot = Slot::Free;
            tiles.by_cell.remove(&cell);
        }
    }
    // A free tile for every cell that has none.
    for cell in wanted {
        if tiles.by_cell.contains_key(&cell) {
            continue;
        }
        let Some(index) = tiles
            .tiles
            .iter()
            .position(|(_, slot)| matches!(slot, Slot::Free))
        else {
            break;
        };
        let heightmap = heightmap.clone();
        let task =
            AsyncComputeTaskPool::get().spawn(async move { tile_collider(&heightmap, cell) });
        tiles.tiles[index].1 = Slot::Building(cell, task);
        tiles.by_cell.insert(cell, index);
    }
    // The ones that have been filled stand.
    for (entity, slot) in &mut tiles.tiles {
        let Slot::Building(cell, task) = slot else {
            continue;
        };
        let Some(collider) = check_ready(task) else {
            continue;
        };
        let cell = *cell;
        let middle = tiles.origin + (cell.as_vec2() + 0.5) * tiles.cell;
        commands
            .entity(*entity)
            .insert((collider, Transform::from_xyz(middle.x, 0.0, middle.y)));
        *slot = Slot::Standing(cell);
    }
}

type Bodies<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Position,
        &'static RigidBody,
        &'static LinearVelocity,
        &'static AngularVelocity,
        Option<&'static HeldForGround>,
        Has<RigidBodyDisabled>,
    ),
>;

/// Takes every dynamic body whose ground does not stand out of the
/// simulation, and puts back the ones whose ground stands again. It runs
/// right after [`place_tiles`] and before the physics step, so a tile and
/// the bodies on it go and come in the same step: nothing falls through
/// and nothing is woken by its ground being taken away.
fn hold_bodies(mut commands: Commands, tiles: Res<TerrainTiles>, bodies: Bodies) {
    for (entity, position, body, linear, angular, held, disabled) in &bodies {
        if *body != RigidBody::Dynamic {
            continue;
        }
        let grounded = tiles.stand_round(position.xz(), BODY_REACH);
        match (grounded, held) {
            // Out of the simulation for someone else's reason: theirs.
            (false, None) if !disabled => {
                commands.entity(entity).insert((
                    RigidBodyDisabled,
                    HeldForGround {
                        linear: linear.0,
                        angular: angular.0,
                    },
                ));
            }
            (true, Some(held)) => {
                commands
                    .entity(entity)
                    .remove::<(RigidBodyDisabled, HeldForGround)>()
                    .insert((LinearVelocity(held.linear), AngularVelocity(held.angular)));
            }
            _ => {}
        }
    }
}

pub(crate) fn build(app: &mut App) {
    // Before the fixed steps of the frame, so that what is decided here
    // has been done when the physics next runs.
    app.add_systems(
        PreUpdate,
        (place_tiles, hold_bodies)
            .chain()
            .run_if(resource_exists::<TerrainTiles>),
    );
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::{mesh::MeshPlugin, time::TimeUpdateStrategy};

    use super::*;
    use crate::{
        physics::{FIXED_HZ, GRAVITY},
        world::map::tests::slice01,
    };

    /// The physics and the tile pool on the first slice, nothing drawn.
    fn app() -> App {
        let (_, heightmap) = slice01();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            MeshPlugin,
            bevy::world_serialization::WorldSerializationPlugin,
            PhysicsPlugins::default(),
        ))
        .insert_resource(Gravity(Vec3::NEG_Y * GRAVITY))
        .insert_resource(Time::<Fixed>::from_hz(FIXED_HZ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / FIXED_HZ,
        )))
        .insert_resource(heightmap.clone());
        build(&mut app);
        let mut commands = app.world_mut().commands();
        spawn(&mut commands, heightmap);
        app.world_mut().flush();
        app.finish();
        app.cleanup();
        app.update();
        app
    }

    /// Steps until every tile asked for stands.
    fn settle(app: &mut App) {
        // What has just been moved is seen where it is a frame later.
        app.update();
        for _ in 0..600 {
            app.update();
            if app.world().resource::<TerrainTiles>().settled() {
                // Once more, for the colliders to be in the world.
                app.update();
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("the tiles never stood");
    }

    fn observer(app: &mut App, xz: Vec2) -> Entity {
        app.world_mut()
            .spawn((
                CollisionObserver::PLAYER,
                Transform::from_xyz(xz.x, 0.0, xz.y),
                GlobalTransform::from_xyz(xz.x, 0.0, xz.y),
            ))
            .id()
    }

    fn move_to(app: &mut App, entity: Entity, xz: Vec2) {
        let mut place = app.world_mut().get_mut::<Transform>(entity).unwrap();
        (place.translation.x, place.translation.z) = (xz.x, xz.y);
    }

    /// The tile entities that stand, by cell.
    fn standing(app: &mut App) -> Vec<(IVec2, Entity)> {
        let tiles = app.world().resource::<TerrainTiles>();
        tiles
            .tiles
            .iter()
            .filter_map(|(entity, slot)| match slot {
                Slot::Standing(cell) => Some((*cell, *entity)),
                _ => None,
            })
            .collect()
    }

    /// Handoff M5: a ray dropped at 1,000 places round an observer hits
    /// the tiles and the height data at the same height, across the
    /// tiles' seams. Prints what a tile costs to build.
    #[test]
    fn tiles_stand_on_the_height_data() {
        let (map, heightmap) = slice01();
        let start = std::time::Instant::now();
        for i in 0..100 {
            std::hint::black_box(tile_collider(heightmap, IVec2::new(i % 32, i / 4)));
        }
        println!("a tile is built in {:?}", start.elapsed() / 100);

        let mut app = app();
        let at = map.spawn.xz;
        observer(&mut app, at);
        settle(&mut app);
        let count = 1000;
        let reach = CollisionObserver::PLAYER.reach;
        let mut worst = 0.0f32;
        let world = app.world_mut();
        let mut tiles =
            world.query_filtered::<(&Collider, &Position, &Rotation), With<TerrainTile>>();
        for i in 0..count {
            let unit = |step: usize| ((i * step % count) as f32 / count as f32) * 2.0 - 1.0;
            let xz = at + Vec2::new(unit(37), unit(91)) * reach;
            let from = Vec3::new(xz.x, 500.0, xz.y);
            let on_tiles = tiles
                .iter(world)
                .filter_map(|(collider, position, rotation)| {
                    collider.cast_ray(position.0, rotation.0, from, Vec3::NEG_Y, 1000.0, true)
                })
                .map(|(distance, _)| 500.0 - distance)
                .fold(f32::MIN, f32::max);
            let on_data = heightmap
                .cast_ray(from, Dir3::NEG_Y, 1000.0)
                .expect("the ray meets the height data")
                .point
                .y;
            let height = heightmap.height_at(xz.x, xz.y);
            worst = worst
                .max((on_tiles - on_data).abs())
                .max((on_data - height).abs());
        }
        println!("tiles against the height data: {worst} m at worst");
        assert!(worst < 1e-3, "the tiles are {worst} m off the height data");
    }

    /// Only the tiles that left the observer's reach are filled again, and
    /// the pool never grows, however far and however often it moves.
    #[test]
    fn only_tiles_out_of_reach_move_and_the_pool_never_grows() {
        let (map, _) = slice01();
        let mut app = app();
        let at = map.spawn.xz;
        let who = observer(&mut app, at);
        settle(&mut app);
        let before = standing(&mut app);
        assert!((1..=4).contains(&before.len()), "{} tiles", before.len());
        let entities = |app: &mut App| {
            let world = app.world_mut();
            world.query::<&TerrainTile>().iter(world).count()
        };
        assert_eq!(entities(&mut app), POOL);

        // A step of 40 m: the cells still in reach keep their tiles.
        move_to(&mut app, who, at + Vec2::new(40.0, 0.0));
        settle(&mut app);
        let after = standing(&mut app);
        let tiles = app.world().resource::<TerrainTiles>();
        for (cell, entity) in &before {
            let reached = tiles
                .cells_round(at + Vec2::new(40.0, 0.0), CollisionObserver::PLAYER.reach)
                .any(|c| c == *cell);
            let kept = after.contains(&(*cell, *entity));
            assert_eq!(reached, kept, "cell {cell}");
        }

        // Round the map and back, with a second observer coming and going.
        for step in 0..200 {
            let angle = step as f32 * 0.37;
            let to = at + Vec2::new(angle.cos(), angle.sin()) * (step as f32 * 3.0);
            move_to(&mut app, who, to);
            if step % 50 == 10 {
                let other = observer(&mut app, to + Vec2::splat(300.0));
                app.update();
                app.world_mut().despawn(other);
            }
            app.update();
            let tiles = app.world().resource::<TerrainTiles>();
            assert!(
                tiles.in_use() <= 8,
                "{} tiles for two observers",
                tiles.in_use()
            );
        }
        assert_eq!(entities(&mut app), POOL);
    }

    /// More observers than the pool can serve: it does not grow, and the
    /// first in line have their ground.
    #[test]
    fn a_short_pool_serves_the_first_in_line() {
        let (map, _) = slice01();
        let mut app = app();
        let first = observer(&mut app, map.spawn.xz);
        for i in 0..40 {
            let xz =
                map.spawn.xz + Vec2::new(-700.0 + 150.0 * (i % 8) as f32, 200.0 * (i / 8) as f32);
            observer(&mut app, xz);
        }
        settle(&mut app);
        let tiles = app.world().resource::<TerrainTiles>();
        assert!(tiles.in_use() <= POOL);
        assert!(tiles.short);
        let _ = first;
        assert!(tiles.stand_round(map.spawn.xz, CollisionObserver::PLAYER.reach));
    }

    /// A loose body dropped where nobody is: it is held where it is until
    /// someone's ground stands under it, then falls onto it, comes to
    /// rest and stays there when its ground is taken away again.
    #[test]
    fn a_body_without_ground_is_held() {
        let (map, heightmap) = slice01();
        let mut app = app();
        let far = map.spawn.xz + Vec2::new(300.0, 0.0);
        let ground = heightmap.height_at(far.x, far.y);
        let who = observer(&mut app, map.spawn.xz);
        let crate_ = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::cuboid(0.5, 0.5, 0.5),
                GameLayer::dynamic(),
                Transform::from_xyz(far.x, ground + 1.0, far.y),
            ))
            .id();
        settle(&mut app);
        for _ in 0..120 {
            app.update();
        }
        let y = |app: &App| app.world().get::<Transform>(crate_).unwrap().translation.y;
        assert!(app.world().get::<HeldForGround>(crate_).is_some());
        assert!(
            (y(&app) - (ground + 1.0)).abs() < 1e-3,
            "it fell while held"
        );

        // Someone comes: it drops the half metre and lies still.
        move_to(&mut app, who, far + Vec2::new(10.0, 0.0));
        settle(&mut app);
        for _ in 0..240 {
            app.update();
        }
        assert!(app.world().get::<HeldForGround>(crate_).is_none());
        let rest = y(&app);
        let lies = app.world().get::<Transform>(crate_).unwrap().translation;
        let under = heightmap.height_at(lies.x, lies.z);
        assert!(
            (rest - (under + 0.25)).abs() < 0.1,
            "it rests {} m up",
            rest - under
        );

        // And goes: it stays exactly there.
        move_to(&mut app, who, map.spawn.xz);
        for _ in 0..240 {
            app.update();
        }
        assert!(app.world().get::<HeldForGround>(crate_).is_some());
        assert!(
            (y(&app) - rest).abs() < 1e-4,
            "it moved when its ground went"
        );
        move_to(&mut app, who, far + Vec2::new(10.0, 0.0));
        settle(&mut app);
        for _ in 0..120 {
            app.update();
        }
        assert!(
            (y(&app) - rest).abs() < 2e-3,
            "it moved when its ground came back"
        );
    }
}
