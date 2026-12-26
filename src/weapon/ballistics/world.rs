/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The bullets of the game (handoff W4): kept in [`Bullets`], flown on
//! the fixed step against Avian's colliders, and told of as they strike
//! ([`BulletHit`], [`BulletImpact`], [`BulletPassed`]). Effects and
//! sounds hang on those (W5, W7); a body that has health is wounded
//! here.

use std::collections::VecDeque;

use avian3d::prelude::*;
use bevy::{ecs::system::SystemParam, prelude::*};

use super::{Chance, Field, Hit, Round, Rules, Shot, Struck, step, terminal, terminal::Outcome};
use crate::{
    character::health::{Condition, Health, HealthRules, Zone},
    inventory::{Definitions, defs::DefId},
    physics::{GameLayer, LayerHas, MadeOf, Material},
    vehicle::Vehicle,
    world::terrain::{Surface, SurfaceTag, Terrain},
};

/// A bullet struck somebody, or a vehicle. Whoever has health is
/// wounded by it; the rest is for what comes later.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct BulletHit {
    /// The body or the vehicle, not the collider of it that was struck.
    pub entity: Entity,
    /// Where on a body; nothing for a vehicle.
    pub zone: Option<Zone>,
    pub damage: f32,
    /// The penetration the bullet had left as it struck.
    pub penetration: f32,
    /// Joules, as it struck.
    pub energy: f32,
    pub point: Vec3,
    /// The way the bullet was going.
    pub way: Vec3,
    pub load: DefId,
    pub shooter: Option<Entity>,
}

/// A bullet struck anything at all: a mark, dust, a sound (W5, W7).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct BulletImpact {
    pub surface: Material,
    /// Joules, as it struck.
    pub energy: f32,
    /// It glanced off.
    pub ricochet: bool,
    /// It went through and came out the far side.
    pub through: bool,
    pub point: Vec3,
    /// The surface's, toward where the bullet came from.
    pub normal: Vec3,
    pub way: Vec3,
    pub speed: f32,
    pub entity: Option<Entity>,
}

/// A bullet went close by somebody it did not hit. Once for each bullet
/// and each body.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct BulletPassed {
    pub near: Entity,
    /// How near, metres, and where it was then.
    pub distance: f32,
    pub point: Vec3,
    pub speed: f32,
    pub shooter: Option<Entity>,
}

/// A bullet to be fired.
#[derive(Clone, Copy, Debug)]
pub struct Launch {
    pub load: DefId,
    pub muzzle: Vec3,
    /// The way it leaves, and how fast.
    pub way: Vec3,
    pub speed: f32,
    pub shooter: Option<Entity>,
    /// Seconds of the step it is fired in that it has left to fly: a
    /// shot that leaves midway through a step flies the rest of it.
    pub lead: f32,
}

struct Live {
    shot: Shot,
    /// The seconds it flies in its first step.
    first: Option<f32>,
    /// Who it has been told to as having passed.
    told: Vec<Entity>,
}

/// Every bullet in the air.
#[derive(Resource)]
pub struct Bullets {
    live: Vec<Live>,
    fired: u32,
    chance: Chance,
}

impl Default for Bullets {
    fn default() -> Self {
        Self {
            live: Vec::new(),
            fired: 0,
            chance: Chance::new(0x5eed),
        }
    }
}

impl Bullets {
    /// Fires one. Says its number; nothing for what is not a round.
    pub fn launch(&mut self, defs: &Definitions, launch: Launch) -> Option<u32> {
        let round = Round::of(defs, launch.load)?;
        let way = launch.way.try_normalize()?;
        self.fired += 1;
        self.live.push(Live {
            shot: Shot {
                id: self.fired,
                round,
                at: launch.muzzle,
                velocity: way * launch.speed,
                age: 0.0,
                travelled: 0.0,
                shooter: launch.shooter,
            },
            first: Some(launch.lead.max(0.0)),
            told: Vec::new(),
        });
        Some(self.fired)
    }

    /// Two rolls from 0 up to 1, for where in its group a shot goes.
    pub fn rolls(&mut self) -> (f32, f32) {
        (self.chance.roll(), self.chance.roll())
    }

    /// The bullets in the air.
    pub fn flying(&self) -> impl Iterator<Item = &Shot> {
        self.live.iter().map(|live| &live.shot)
    }

    pub fn len(&self) -> usize {
        self.live.len()
    }
}

/// What became of one of the last shots: for the Weapon tab.
#[derive(Clone, Debug)]
pub struct Trail {
    pub id: u32,
    pub load: DefId,
    /// As it left.
    pub speed: f32,
    /// When it left, seconds of the game's clock.
    pub fired: f32,
    /// Where it has been, a point a step.
    pub points: Vec<Vec3>,
    pub hits: Vec<Hit>,
    /// It no longer flies: after this many seconds and metres.
    pub ended: Option<(f32, f32)>,
}

/// How many shots are kept.
pub const TRAILS: usize = 20;

/// The last shots fired, the newest last.
#[derive(Resource, Default)]
pub struct Trails(pub VecDeque<Trail>);

impl Trails {
    fn of(&mut self, id: u32) -> Option<&mut Trail> {
        self.0.iter_mut().rev().find(|trail| trail.id == id)
    }
}

/// When the bullets fly, on the fixed step.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BulletsFly;

/// What the colliders are, to a bullet.
#[derive(SystemParam)]
pub struct Colliders<'w, 's> {
    spatial: SpatialQuery<'w, 's>,
    parents: Query<'w, 's, &'static ChildOf>,
    made: Query<'w, 's, &'static MadeOf>,
    layers: Query<'w, 's, &'static CollisionLayers>,
    tags: Query<'w, 's, &'static SurfaceTag>,
    terrain: Query<'w, 's, (), With<Terrain>>,
    sensors: Query<'w, 's, (), With<Sensor>>,
}

/// How far ahead the far side of a thing is looked for, metres: what
/// is thicker than this has none.
const FAR_SIDE: f32 = 3.0;

impl Colliders<'_, '_> {
    /// The entity itself and what it is a child of, upwards.
    fn line(&self, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        std::iter::once(entity).chain(self.parents.iter_ancestors(entity))
    }

    /// What a collider is made of: what it or its body says, or else
    /// what its layer and its footstep surface make likely.
    pub fn material(&self, entity: Entity) -> Material {
        if let Some(made) = self.line(entity).find_map(|at| self.made.get(at).ok()) {
            return made.0;
        }
        let layers = self
            .layers
            .get(entity)
            .map_or(LayerHas::Other, LayerHas::of);
        let tarmac = if self.terrain.contains(entity) {
            Some(false)
        } else {
            self.tags
                .get(entity)
                .ok()
                .map(|tag| tag.0 == Surface::Tarmac)
        };
        Material::guess(layers, tarmac)
    }
}

impl Field for Colliders<'_, '_> {
    fn first(&self, from: Vec3, way: Dir3, reach: f32, skip: Option<Entity>) -> Option<Struck> {
        let filter = SpatialQueryFilter::from_mask(GameLayer::bullet_query_mask());
        let wanted = |entity: Entity| {
            !self.sensors.contains(entity)
                && skip.is_none_or(|skip| self.line(entity).all(|at| at != skip))
        };
        let hit = self
            .spatial
            .cast_ray_predicate(from, way, reach, true, &filter, &wanted)?;
        let material = self.material(hit.entity);
        // The far side: looked for from ahead, back along the way. The
        // ground has none, and neither has what is thicker than can be
        // looked through.
        let through = if self.terrain.contains(hit.entity) {
            None
        } else {
            let point = from + way * hit.distance;
            let same = |entity: Entity| entity == hit.entity;
            self.spatial
                .cast_ray_predicate(point + way * FAR_SIDE, -way, FAR_SIDE, true, &filter, &same)
                .filter(|back| back.distance > 0.0)
                .map(|back| (FAR_SIDE - back.distance).max(0.0))
        };
        Some(Struck {
            distance: hit.distance,
            normal: hit.normal,
            material,
            through,
            entity: Some(hit.entity),
        })
    }
}

/// Who a bullet can wound or damage, and where they are.
#[derive(SystemParam)]
pub struct Bodies<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    healths: Query<'w, 's, (Entity, &'static GlobalTransform), With<Health>>,
    vehicles: Query<'w, 's, (), With<Vehicle>>,
    boxes: Query<'w, 's, &'static ColliderAabb>,
}

impl Bodies<'_, '_> {
    /// What a hit on a collider does to the body or the vehicle it is
    /// part of; nothing for anything else.
    fn hit(&self, rules: &Rules, round: &Round, hit: &Hit, roll: f32) -> Option<BulletHit> {
        let struck = hit.entity?;
        let line = || std::iter::once(struck).chain(self.parents.iter_ancestors(struck));
        // Its damage is listed at its listed speed; slower, it does
        // less, as its energy.
        let share = (hit.speed / round.listed_ms.max(1.0)).min(1.0);
        let mut damage = round.damage * share * share;
        let told = |entity: Entity, zone: Option<Zone>, damage: f32| BulletHit {
            entity,
            zone,
            damage,
            penetration: hit.power,
            energy: hit.energy,
            point: hit.point,
            way: hit.way,
            load: hit.load,
            shooter: hit.shooter,
        };
        if let Some((body, placed)) = line().find_map(|at| self.healths.get(at).ok()) {
            // Where on the body: by the box of what was struck.
            let zone = self.boxes.get(struck).map_or(Zone::Thorax, |aabb| {
                let size = aabb.max - aabb.min;
                let middle = (aabb.max + aabb.min) * 0.5;
                let height = (hit.point.y - aabb.min.y) / size.y.max(1e-3);
                let half = 0.5 * size.x.min(size.z).max(1e-3);
                let side = (hit.point - middle).dot(*placed.right()) / half;
                terminal::zone(height, side)
            });
            if hit.speed > rules.fragment_above_ms && roll < round.fragment_chance {
                damage *= rules.fragment_damage;
            }
            return Some(told(body, Some(zone), damage));
        }
        let vehicle = line().find(|at| self.vehicles.contains(*at))?;
        Some(told(vehicle, None, damage))
    }
}

type Writers<'w> = (
    MessageWriter<'w, BulletHit>,
    MessageWriter<'w, BulletImpact>,
    MessageWriter<'w, BulletPassed>,
);

/// How far a bullet has to be from the muzzle before it can be told to
/// its own shooter as having passed, metres.
const OWN_SHOT: f32 = 30.0;

/// Flies every bullet one step.
fn fly(
    time: Res<Time>,
    rules: Res<Rules>,
    mut bullets: ResMut<Bullets>,
    mut trails: ResMut<Trails>,
    colliders: Colliders,
    bodies: Bodies,
    (mut hit, mut impact, mut passed): Writers,
) {
    if bullets.live.is_empty() {
        return;
    }
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let Bullets { live, chance, .. } = &mut *bullets;
    let mut hits = Vec::new();
    live.retain_mut(|live| {
        let seconds = live.first.take().unwrap_or(dt);
        let before = live.shot.at;
        if trails.of(live.shot.id).is_none() {
            trails.0.push_back(Trail {
                id: live.shot.id,
                load: live.shot.round.load,
                speed: live.shot.velocity.length(),
                fired: now,
                points: vec![before],
                hits: Vec::new(),
                ended: None,
            });
            while trails.0.len() > TRAILS {
                trails.0.pop_front();
            }
        }
        hits.clear();
        let flies = step(
            &mut live.shot,
            seconds,
            &rules,
            &colliders,
            chance,
            &mut hits,
        );
        let mut wounded = Vec::new();
        for struck in &hits {
            impact.write(BulletImpact {
                surface: struck.material,
                energy: struck.energy,
                ricochet: matches!(struck.outcome, Outcome::Glanced { .. }),
                through: matches!(struck.outcome, Outcome::Through { .. }),
                point: struck.point,
                normal: struck.normal,
                way: struck.way,
                speed: struck.speed,
                entity: struck.entity,
            });
            if let Some(told) = bodies.hit(&rules, &live.shot.round, struck, chance.roll()) {
                wounded.push(told.entity);
                hit.write(told);
            }
        }
        // Whoever it went close by.
        let speed = live.shot.velocity.length();
        for (body, placed) in &bodies.healths {
            let own = live.shot.shooter == Some(body) && live.shot.travelled < OWN_SHOT;
            if own || wounded.contains(&body) || live.told.contains(&body) {
                continue;
            }
            // The middle of a body is about a metre over its feet.
            let ear = placed.translation() + Vec3::Y;
            let along = live.shot.at - before;
            let share = if along.length_squared() > 1e-6 {
                ((ear - before).dot(along) / along.length_squared()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            // Still coming nearer at the end of the step: it has not
            // passed yet, and may not.
            if share >= 1.0 {
                continue;
            }
            let point = before + along * share;
            let distance = point.distance(ear);
            if distance <= rules.passed_within_m {
                live.told.push(body);
                passed.write(BulletPassed {
                    near: body,
                    distance,
                    point,
                    speed,
                    shooter: live.shot.shooter,
                });
            }
        }
        if let Some(trail) = trails.of(live.shot.id) {
            trail.points.extend(hits.iter().map(|hit| hit.point));
            trail.hits.extend(hits.iter().copied());
            if flies || hits.is_empty() {
                trail.points.push(live.shot.at);
            }
            if !flies {
                trail.ended = Some((live.shot.age, live.shot.travelled));
            }
        }
        flies
    });
}

/// Wounds whoever a bullet hit: the zone loses the damage and bleeds,
/// heavily from a heavy hit.
fn wound(
    rules: Res<Rules>,
    health_rules: Res<HealthRules>,
    mut hits: MessageReader<BulletHit>,
    mut bodies: Query<&mut Health>,
) {
    for hit in hits.read() {
        let (Ok(mut health), Some(zone)) = (bodies.get_mut(hit.entity), hit.zone) else {
            continue;
        };
        health.damage(&health_rules, zone, hit.damage);
        let bleed = if hit.damage >= rules.heavy_bleed_damage {
            Condition::HeavyBleed
        } else {
            Condition::LightBleed
        };
        health.set(zone, bleed, true);
    }
}

pub(in crate::weapon) fn build(app: &mut App) {
    app.add_message::<BulletHit>()
        .add_message::<BulletImpact>()
        .add_message::<BulletPassed>()
        .init_resource::<Bullets>()
        .init_resource::<Trails>()
        .add_systems(FixedUpdate, (fly, wound).chain().in_set(BulletsFly));
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use bevy::{mesh::MeshPlugin, time::TimeUpdateStrategy};

    use super::*;
    use crate::{
        inventory::defs::ammo::Case,
        physics::{FIXED_HZ, GRAVITY},
        weapon::ballistics::cases::{self, Cases, SpentCase, Thrown},
    };

    fn app() -> App {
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
        .insert_resource(Rules::from_repository())
        .insert_resource(HealthRules::from_repository())
        .insert_resource(Definitions::from_repository());
        build(&mut app);
        cases::build(&mut app);
        app.finish();
        app.cleanup();
        app.update();
        app
    }

    fn slab(app: &mut App, at: Vec3, size: Vec3) -> Entity {
        app.world_mut()
            .spawn((
                RigidBody::Static,
                Collider::cuboid(size.x, size.y, size.z),
                GameLayer::terrain(),
                Transform::from_translation(at),
            ))
            .id()
    }

    fn fire(app: &mut App, muzzle: Vec3, way: Vec3, shooter: Option<Entity>) {
        let world = app.world_mut();
        let load = world
            .resource::<Definitions>()
            .find("AMMO_556X45_M855")
            .unwrap();
        world.resource_scope(|world, mut bullets: Mut<Bullets>| {
            let launch = Launch {
                load,
                muzzle,
                way,
                speed: 848.0,
                shooter,
                lead: 1.0 / FIXED_HZ as f32,
            };
            bullets.launch(world.resource::<Definitions>(), launch);
        });
    }

    fn drain<M: Message + Clone>(app: &mut App, into: &mut Vec<M>) {
        into.extend(app.world_mut().resource_mut::<Messages<M>>().drain());
    }

    /// A shot down a range of real colliders: through a plank, through
    /// a body, which is wounded where it was struck, and into a wall,
    /// where it stays. Each is told, in order, where it happened.
    #[test]
    fn a_bullet_strikes_what_avian_has() {
        let mut app = app();
        let plank = slab(
            &mut app,
            Vec3::new(0.0, 1.5, -10.0),
            Vec3::new(2.0, 3.0, 0.05),
        );
        app.world_mut()
            .entity_mut(plank)
            .insert(MadeOf(Material::SoftWood));
        let rules = HealthRules::from_repository();
        let body = app
            .world_mut()
            .spawn((
                Health::full(&rules),
                RigidBody::Kinematic,
                Collider::capsule(0.3, 1.2),
                GameLayer::player(),
                Transform::from_xyz(0.0, 0.9, -15.0),
            ))
            .id();
        slab(
            &mut app,
            Vec3::new(0.0, 1.5, -20.0),
            Vec3::new(4.0, 3.0, 0.10),
        );
        // Somebody off to the side of the line, who is not hit.
        let near = app
            .world_mut()
            .spawn((Health::full(&rules), Transform::from_xyz(2.0, 0.0, -5.0)))
            .id();
        // The colliders are known to the queries after a step.
        app.update();
        fire(&mut app, Vec3::new(0.0, 1.3, 0.0), Vec3::NEG_Z, None);
        let (mut impacts, mut hits, mut passed) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..6 {
            app.update();
            drain::<BulletImpact>(&mut app, &mut impacts);
            drain::<BulletHit>(&mut app, &mut hits);
            drain::<BulletPassed>(&mut app, &mut passed);
        }
        let seen: Vec<(Material, bool, f32)> = impacts
            .iter()
            .map(|impact| (impact.surface, impact.through, -impact.point.z))
            .collect();
        assert_eq!(seen.len(), 3, "{seen:?}");
        assert_eq!((seen[0].0, seen[0].1), (Material::SoftWood, true));
        assert!((seen[0].2 - 9.975).abs() < 0.01, "{seen:?}");
        assert_eq!((seen[1].0, seen[1].1), (Material::Flesh, true));
        assert!((seen[1].2 - 14.7).abs() < 0.02, "{seen:?}");
        assert_eq!((seen[2].0, seen[2].1), (Material::Concrete, false));
        assert!((seen[2].2 - 19.95).abs() < 0.01, "{seen:?}");
        assert!(impacts[1].speed < impacts[0].speed && impacts[2].speed < impacts[1].speed);
        assert!(impacts.iter().all(|impact| impact.normal.z > 0.99));
        // The body: struck in the chest, wounded there and bleeding.
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].entity, hits[0].zone), (body, Some(Zone::Thorax)));
        assert!(hits[0].damage > 30.0 && hits[0].energy > 1000.0);
        let health = app.world().get::<Health>(body).unwrap();
        assert!(health.zone(Zone::Thorax).health < rules.most(Zone::Thorax));
        assert!(
            health.has(Zone::Thorax, Condition::HeavyBleed)
                || health.has(Zone::Thorax, Condition::LightBleed)
        );
        // The bystander was passed, once, two metres off; the body that
        // was hit was not.
        assert_eq!(passed.len(), 1, "{passed:?}");
        assert_eq!(passed[0].near, near);
        assert!((passed[0].distance - 2.02).abs() < 0.05, "{passed:?}");
        // Nothing flies on, and the tab has the whole of it.
        assert_eq!(app.world().resource::<Bullets>().len(), 0);
        let trails = app.world().resource::<Trails>();
        assert_eq!(trails.0.len(), 1);
        assert_eq!(trails.0[0].hits.len(), 3);
        assert!(trails.0[0].ended.is_some());
    }

    /// The shooter's own body is not in the way of the muzzle, and the
    /// ground has no far side.
    #[test]
    fn the_shooter_is_not_struck_and_the_ground_stops_it() {
        let mut app = app();
        let rules = HealthRules::from_repository();
        let shooter = app
            .world_mut()
            .spawn((
                Health::full(&rules),
                RigidBody::Kinematic,
                Collider::capsule(0.3, 1.2),
                GameLayer::player(),
                Transform::from_xyz(0.0, 0.9, 0.0),
            ))
            .id();
        let ground = slab(
            &mut app,
            Vec3::new(0.0, -0.5, 0.0),
            Vec3::new(400.0, 1.0, 400.0),
        );
        app.world_mut().entity_mut(ground).insert(Terrain);
        app.update();
        // From inside the shooter's capsule, down at the ground ahead.
        let way = Vec3::new(0.0, -0.3, -1.0).normalize();
        fire(&mut app, Vec3::new(0.0, 1.3, -0.1), way, Some(shooter));
        let (mut impacts, mut hits) = (Vec::new(), Vec::new());
        for _ in 0..4 {
            app.update();
            drain::<BulletImpact>(&mut app, &mut impacts);
            drain::<BulletHit>(&mut app, &mut hits);
        }
        assert!(hits.is_empty(), "{hits:?}");
        // Steep into soil: it stays there.
        assert_eq!(impacts.len(), 1, "{impacts:?}");
        assert_eq!(impacts[0].surface, Material::Soil);
        assert!(!impacts[0].through && !impacts[0].ricochet);
        assert!(impacts[0].point.y.abs() < 0.01);
        assert_eq!(app.world().resource::<Bullets>().len(), 0);
    }

    /// What it costs: a hundred bullets in the air over a range with
    /// walls on it and sixty-four cases lying about, each fixed step,
    /// against the same range with neither. Printed for the record
    /// (`cargo test bullets_and_cases_cost -- --ignored --nocapture`).
    /// A timing, so it is run alone and not with the rest.
    #[test]
    #[ignore = "a timing: run it alone"]
    fn bullets_and_cases_cost_little() {
        let mut app = app();
        slab(
            &mut app,
            Vec3::new(0.0, -0.5, 0.0),
            Vec3::new(2000.0, 1.0, 2000.0),
        );
        for wall in 0..40 {
            let along = 20.0 + 15.0 * wall as f32;
            let across = ((wall * 7) % 11) as f32 * 4.0 - 20.0;
            slab(
                &mut app,
                Vec3::new(across, 1.5, -along),
                Vec3::new(3.0, 3.0, 0.2),
            );
        }
        app.update();
        const STEPS: u32 = 240;
        let run = |app: &mut App, loaded: bool| {
            let started = Instant::now();
            for step in 0..STEPS {
                if loaded {
                    // Keep a hundred in the air: fanned out over the
                    // walls, a little upward.
                    let flying = app.world().resource::<Bullets>().len();
                    for shot in flying..100 {
                        let turn = ((shot as u32 * 37 + step * 13) % 100) as f32 / 100.0 - 0.5;
                        let way = Vec3::new(turn * 0.2, 0.004 + 0.0004 * shot as f32, -1.0);
                        fire(app, Vec3::new(0.0, 1.5, 0.0), way, None);
                    }
                }
                app.update();
            }
            started.elapsed().as_secs_f64() * 1000.0 / f64::from(STEPS)
        };
        let empty = run(&mut app, false);
        // Sixty-four cases, and more asked for than are kept.
        for case in 0..80 {
            app.world_mut().resource_mut::<Cases>().throw(Thrown {
                at: Vec3::new(0.3, 1.2, 0.0),
                turned: Quat::IDENTITY,
                out: Vec3::X,
                back: Vec3::Z,
                case: if case % 2 == 0 {
                    Case::Brass
                } else {
                    Case::Nickel
                },
                carried: Vec3::ZERO,
            });
            app.update();
        }
        let world = app.world_mut();
        let kept = world.query::<&SpentCase>().iter(world).count();
        assert_eq!(kept, 64);
        let loaded = run(&mut app, true);
        let flying = app.world().resource::<Bullets>().len();
        println!(
            "fixed step: {empty:.3} ms with nothing, {loaded:.3} ms with {flying} bullets and {kept} cases: {:.3} ms for them",
            loaded - empty
        );
        assert!(flying >= 80, "{flying} in the air");
        assert!(loaded - empty < 2.0, "{:.3} ms a step", loaded - empty);
    }

    /// There are never more cases than the most: the oldest is taken up
    /// again. Each is put away when it has lain its time, and taken out
    /// again for the next shot.
    #[test]
    fn the_cases_are_kept_and_used_again() {
        let mut app = app();
        slab(
            &mut app,
            Vec3::new(0.0, -0.5, 0.0),
            Vec3::new(50.0, 1.0, 50.0),
        );
        let most = Rules::from_repository().cases.most;
        let throw = |app: &mut App, case: Case| {
            app.world_mut().resource_mut::<Cases>().throw(Thrown {
                at: Vec3::new(0.3, 1.2, 0.0),
                turned: Quat::IDENTITY,
                out: Vec3::X,
                back: Vec3::Z,
                case,
                carried: Vec3::ZERO,
            });
            app.update();
        };
        let count = |app: &mut App| {
            let world = app.world_mut();
            let all = world.query::<&SpentCase>().iter(world).count();
            let away = world
                .query_filtered::<&SpentCase, With<RigidBodyDisabled>>()
                .iter(world)
                .count();
            (all, away)
        };
        for _ in 0..most + 16 {
            throw(&mut app, Case::Brass);
        }
        assert_eq!(count(&mut app), (most, 0));
        // Two seconds on they have fallen to the ground and lie on it,
        // to the right.
        for _ in 0..120 {
            app.update();
        }
        {
            let world = app.world_mut();
            let low = world
                .query::<(&SpentCase, &Transform)>()
                .iter(world)
                .filter(|(_, at)| at.translation.y < 0.05 && at.translation.x > 0.3)
                .count();
            assert_eq!(low, most, "on the ground");
        }
        // Twenty seconds on: all put away.
        for _ in 0..(21.0 * FIXED_HZ) as usize {
            app.update();
        }
        assert_eq!(count(&mut app), (most, most));
        // The next one is one of them, taken out again.
        throw(&mut app, Case::Nickel);
        app.update();
        assert_eq!(count(&mut app), (most, most - 1));
    }
}
