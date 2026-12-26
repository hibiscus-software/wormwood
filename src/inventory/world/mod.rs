/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Items lying in the world. [`Items`] says which instances are in the
//! world; this module gives each of them a body there and takes it away
//! when the instance goes somewhere else, so the two cannot disagree.
//!
//! A world item is its instance's scene in a box collider made from the
//! model's bounds, on a dynamic body that settles and goes to sleep. It
//! rests on the ground and on props; the player walks through it.

use std::collections::HashMap;

use avian3d::prelude::*;
use bevy::prelude::*;
use serde::Deserialize;

use crate::{core::tiered_textures::on_disk, physics::GameLayer};

use super::{
    defs::{Bounds, DefId, Definitions},
    instance::{Holder, Instance, ItemId, Items, Location},
    model::{ModelSystems, Spec, assembly},
    scene::{Hidden, item_scene},
    storage::Ground,
};

/// The data file, under `assets/`.
const RULES_FILE: &str = "data/inventory.ron";

/// The box of an item whose model could not be read.
const UNKNOWN_SIZE: f32 = 0.1;

/// The numbers of picking up and putting down (`assets/data/inventory.ron`).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub reach: f32,
    pub drop_ahead: f32,
    pub drop_below: f32,
    /// What is put down out of the hands stands this far in front of
    /// whoever carried it, its base this far above their feet.
    pub put_ahead: f32,
    pub put_above: f32,
    pub chest_height: f32,
    pub thinnest_collider: f32,
    /// Seconds a round takes into a magazine, off a clip, and out.
    pub load_seconds: f32,
    pub clip_load_seconds: f32,
    pub unload_seconds: f32,
}

impl Rules {
    /// How long rounds take to handle.
    pub fn timing(&self) -> super::ammo::Timing {
        super::ammo::Timing {
            load: self.load_seconds,
            clip_load: self.clip_load_seconds,
            unload: self.unload_seconds,
        }
    }
}

impl Rules {
    pub fn load() -> Self {
        let path = on_disk(RULES_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let rules: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        assert!(
            rules.reach > 0.0 && rules.thinnest_collider > 0.0,
            "{RULES_FILE}: reach and thinnest_collider must be above zero"
        );
        rules
    }
}

#[cfg(test)]
impl Rules {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(
            include_str!("../../../assets/data/inventory.ron"),
            RULES_FILE,
        )
    }
}

/// The body of an instance that lies in the world.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldItem(pub ItemId);

/// The model of a body that is put together from parts, and the box it
/// was last given: a weapon's box changes as parts go on and come off.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Assembled {
    model: Entity,
    bounds: Option<Bounds>,
}

/// Where a holder's eyes and chest are and which way it faces, for reach
/// and for putting things down. Whoever moves the holder keeps it.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct HolderPose {
    pub eye: Vec3,
    pub chest: Vec3,
    /// The ground under the holder.
    pub feet: Vec3,
    /// Radians around +Y; 0 faces -Z.
    pub yaw: f32,
}

/// The bodies of the instances in the world, and where the ones that have
/// none yet are to be put.
#[derive(Resource, Default)]
pub struct WorldItems {
    entities: HashMap<ItemId, Entity>,
    places: HashMap<ItemId, Transform>,
}

#[cfg(test)]
impl WorldItems {
    pub fn entity(&self, id: ItemId) -> Option<Entity> {
        self.entities.get(&id).copied()
    }
}

/// Makes a new instance lying at `at` (the middle of its box).
pub fn spawn_in_world(
    items: &mut Items,
    world: &mut WorldItems,
    defs: &Definitions,
    def: DefId,
    finish: u8,
    at: Transform,
) -> ItemId {
    let id = items.create(defs, def, finish, Location::World);
    world.places.insert(id, at);
    id
}

/// Lays an instance that is nowhere yet (a weapon just put together) in
/// the world at `at`, on its side.
pub fn lay_in_world(world: &mut WorldItems, id: ItemId, at: Transform) {
    world
        .places
        .insert(id, at.with_rotation(at.rotation * on_its_side()));
}

/// The turn that lays what is put together from parts on its right side:
/// a rifle let go of does not stand on its magazine.
fn on_its_side() -> Quat {
    Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2)
}

/// When the bodies are brought in step with [`Items`].
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WorldItemSystems;

pub(super) fn build(app: &mut App) {
    app.insert_resource(Rules::load())
        .init_resource::<WorldItems>()
        .add_systems(Update, systems());
}

fn systems() -> bevy::ecs::schedule::ScheduleConfigs<bevy::ecs::system::ScheduleSystem> {
    (
        place_drops,
        sync.run_if(resource_changed::<Items>),
        reach_ground,
    )
        .chain()
        .in_set(WorldItemSystems)
        .before(ModelSystems)
}

/// The scene an instance lies in the world as, and its bounds: for what
/// is put together from parts, the bounds of the whole.
fn lying(items: &Items, defs: &Definitions, item: &Instance) -> (Lying, Option<Bounds>) {
    let def = defs.get(item.def);
    let (models, hidden) = def.look(item);
    let scene = models.world.as_ref().unwrap_or(&models.inventory);
    let bounds = if def.assembles() {
        Spec::of(items, defs, item.id).bounds(defs)
    } else {
        defs.bounds(scene)
    };
    (Lying(scene.clone(), hidden), bounds)
}

/// What a lying thing that is one scene looks like: the scene and the
/// nodes of it that are hidden. A stack that grows into a heap, or a
/// carton that is opened, is laid there again as it looks now.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
struct Lying(String, Vec<String>);

/// The box collider of a model with these bounds, and its middle.
fn boxed(rules: &Rules, bounds: Option<Bounds>) -> (Vec3, Collider) {
    let (centre, size) = bounds.map_or((Vec3::ZERO, Vec3::splat(UNKNOWN_SIZE)), |bounds| {
        (bounds.centre(), bounds.size())
    });
    let size = size.max(Vec3::splat(rules.thinnest_collider));
    (centre, Collider::cuboid(size.x, size.y, size.z))
}

/// Gives what holders have just let go of a place in front of them:
/// dropped from the chest, or stood upright on the ground from the hands.
fn place_drops(
    mut items: ResMut<Items>,
    mut world: ResMut<WorldItems>,
    defs: Res<Definitions>,
    rules: Res<Rules>,
    holders: Query<(&Holder, &HolderPose)>,
) {
    if items.drops.is_empty() && items.placed.is_empty() {
        return;
    }
    let placed = std::mem::take(&mut items.placed);
    for (id, by) in placed {
        let Some((_, pose)) = holders.iter().find(|(holder, _)| **holder == by) else {
            continue;
        };
        let Some(item) = items.get(id) else {
            continue;
        };
        let facing = Quat::from_rotation_y(pose.yaw);
        // The body is the middle of the model's box: half its height
        // above where its base stands.
        let half = lying(&items, &defs, item)
            .1
            .map_or(0.5 * UNKNOWN_SIZE, |bounds| 0.5 * bounds.size().y);
        let at =
            pose.feet + facing * Vec3::NEG_Z * rules.put_ahead + Vec3::Y * (rules.put_above + half);
        world
            .places
            .insert(id, Transform::from_translation(at).with_rotation(facing));
    }
    let drops = std::mem::take(&mut items.drops);
    for (id, by) in drops {
        let Some((_, pose)) = holders.iter().find(|(holder, _)| **holder == by) else {
            continue;
        };
        let mut facing = Quat::from_rotation_y(pose.yaw);
        if items
            .get(id)
            .is_some_and(|item| defs.get(item.def).assembles())
        {
            facing *= on_its_side();
        }
        let at = pose.chest + facing * Vec3::NEG_Z * rules.drop_ahead - Vec3::Y * rules.drop_below;
        world
            .places
            .insert(id, Transform::from_translation(at).with_rotation(facing));
    }
}

/// Spawns a body for every instance in the world that has none, removes
/// the body of every instance that has left it, and keeps a pack's mass
/// that of what it holds.
#[allow(clippy::too_many_arguments)]
fn sync(
    mut commands: Commands,
    items: Res<Items>,
    defs: Res<Definitions>,
    rules: Res<Rules>,
    mut world: ResMut<WorldItems>,
    masses: Query<&Mass>,
    mut assembled: Query<(&mut Assembled, &mut Transform)>,
    mut models: Query<&mut Transform, Without<Assembled>>,
    looks: Query<&Lying>,
) {
    let world = &mut *world;
    world.entities.retain(|id, entity| {
        let stays = items
            .get(*id)
            .is_some_and(|item| item.loc == Location::World);
        if !stays {
            commands.entity(*entity).despawn();
        }
        stays
    });
    for item in items.iter().filter(|item| item.loc == Location::World) {
        let mass = Mass(items.loaded_weight(&defs, item.id).max(0.01));
        if let Some(entity) = world.entities.get(&item.id).copied() {
            let entity = &entity;
            // It looks otherwise than it did (rounds went, a carton was
            // opened): it is taken up and laid in the same place below.
            let look = lying(&items, &defs, item).0;
            if looks.get(*entity).is_ok_and(|now| *now != look)
                && let Ok(at) = models.get(*entity)
            {
                world.places.insert(item.id, *at);
                world.entities.remove(&item.id);
                commands.entity(*entity).despawn();
            }
        }
        if let Some(entity) = world.entities.get(&item.id) {
            if masses.get(*entity).is_ok_and(|now| *now != mass) {
                commands.entity(*entity).insert(mass);
            }
            // A part went on or came off, or something on it moved: the
            // box is the whole's again, about the same place.
            if let Ok((mut shape, mut body)) = assembled.get_mut(*entity) {
                let (_, bounds) = lying(&items, &defs, item);
                if shape.bounds != bounds {
                    let (old, _) = boxed(&rules, shape.bounds);
                    let (centre, collider) = boxed(&rules, bounds);
                    let shift = body.rotation * (centre - old);
                    body.translation += shift;
                    if let Ok(mut model) = models.get_mut(shape.model) {
                        model.translation = -centre;
                    }
                    shape.bounds = bounds;
                    commands.entity(*entity).insert(collider);
                }
            }
            continue;
        }
        let Some(at) = world.places.remove(&item.id) else {
            continue;
        };
        let (scene, bounds) = lying(&items, &defs, item);
        let (centre, collider) = boxed(&rules, bounds);
        let mut body = commands.spawn((
            WorldItem(item.id),
            Name::new(format!("Item {}", defs.get(item.def).id)),
            RigidBody::Dynamic,
            collider,
            mass,
            GameLayer::item(),
            TransformInterpolation,
            at,
            Visibility::default(),
        ));
        let entity = body.id();
        // The body is the middle of the model's box.
        let seat = Transform::from_translation(-centre);
        if defs.get(item.def).assembles() {
            let spec = Spec::of(&items, &defs, item.id);
            let model = body
                .commands()
                .spawn((assembly(spec, Some(item.id), seat), ChildOf(entity)))
                .id();
            body.insert(Assembled { model, bounds });
        } else {
            body.with_child((item_scene(&scene.0, seat), Hidden(scene.1.clone())));
            body.insert(scene);
        }
        world.entities.insert(item.id, entity);
    }
    world.places.retain(|id, _| items.get(*id).is_some());
}

/// Keeps each holder's Ground: what lies within reach of its chest (an
/// arm's length and a stoop), each thing at the cell it was first given.
fn reach_ground(
    items: Res<Items>,
    defs: Res<Definitions>,
    rules: Res<Rules>,
    mut holders: Query<(&HolderPose, &mut Ground)>,
    lying: Query<(&WorldItem, &Transform)>,
) {
    for (pose, mut ground) in &mut holders {
        let mut near: Vec<(f32, ItemId)> = lying
            .iter()
            .map(|(item, at)| (at.translation.distance(pose.chest), item.0))
            .filter(|(distance, _)| *distance <= rules.reach)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let is_near = |id: ItemId| near.iter().any(|(_, other)| *other == id);
        let gone = ground.iter().any(|(id, _)| {
            !is_near(id) || items.get(id).is_none_or(|item| item.loc != Location::World)
        });
        let new = near.iter().any(|(_, id)| !ground.contains(*id));
        if !gone && !new {
            continue;
        }
        let ground = &mut *ground;
        ground.keep(&items, is_near);
        for (_, id) in &near {
            ground.admit(&items, &defs, *id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{
        actions::{ActionId, commit},
        storage::Grid,
    };

    const HOLDER: Holder = Holder(0);

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(Definitions::from_repository())
            .insert_resource(Rules::from_repository())
            .init_resource::<Items>()
            .init_resource::<WorldItems>()
            .add_systems(Update, systems());
        let pose = HolderPose {
            eye: Vec3::new(0.0, 1.7, 0.0),
            chest: Vec3::new(0.0, 1.3, 0.0),
            feet: Vec3::ZERO,
            yaw: 0.0,
        };
        let holder = app
            .world_mut()
            .spawn((HOLDER, pose, Ground::default()))
            .id();
        (app, holder)
    }

    fn spawn(app: &mut App, def: &str, at: Vec3) -> ItemId {
        app.world_mut()
            .resource_scope(|world, mut items: Mut<Items>| {
                world.resource_scope(|world, mut lying: Mut<WorldItems>| {
                    let defs = world.resource::<Definitions>();
                    let def = defs.find(def).unwrap();
                    spawn_in_world(
                        &mut items,
                        &mut lying,
                        defs,
                        def,
                        0,
                        Transform::from_translation(at),
                    )
                })
            })
    }

    fn act(app: &mut App, holder: Entity, id: ItemId, action: ActionId) {
        let world = app.world_mut();
        let mut ground = world.entity_mut(holder).take::<Ground>().unwrap();
        world.resource_scope(|world, mut items: Mut<Items>| {
            let defs = world.resource::<Definitions>();
            commit(&mut items, defs, &mut ground, HOLDER, id, action).unwrap();
        });
        world.entity_mut(holder).insert(ground);
    }

    fn body(app: &App, id: ItemId) -> Option<Vec3> {
        let entity = app.world().resource::<WorldItems>().entity(id)?;
        Some(app.world().get::<Transform>(entity)?.translation)
    }

    /// An instance in the world has a body; taken, it has none; dropped,
    /// it has one again a metre in front of the holder at chest height. A
    /// dropped pack still holds what was in it.
    #[test]
    fn bodies_follow_the_instances() {
        let (mut app, holder) = app();
        let gauze = spawn(&mut app, "MED_DRESS_GAUZE", Vec3::new(0.5, 0.1, -0.5));
        let pack = spawn(&mut app, "GEAR_PACK_RD54", Vec3::new(-0.5, 0.2, -0.5));
        let far = spawn(&mut app, "MED_DRESS_IPP1", Vec3::new(9.0, 0.1, 0.0));
        app.update();
        assert!(body(&app, gauze).is_some() && body(&app, far).is_some());
        let ground = app.world().get::<Ground>(holder).unwrap().clone();
        assert!(ground.contains(gauze) && ground.contains(pack));
        assert!(!ground.contains(far), "9 m away is out of reach");

        act(&mut app, holder, pack, ActionId::Equip);
        act(&mut app, holder, gauze, ActionId::Take);
        app.update();
        assert!(body(&app, gauze).is_none() && body(&app, pack).is_none());
        assert_eq!(app.world().get::<Ground>(holder).unwrap().len(), 0);

        act(&mut app, holder, gauze, ActionId::ToPack);
        act(&mut app, holder, pack, ActionId::Drop);
        app.update();
        let at = body(&app, pack).expect("a dropped pack lies in the world");
        let rules = *app.world().resource::<Rules>();
        let ahead = Vec3::new(0.0, 1.3 - rules.drop_below, -rules.drop_ahead);
        assert!(at.distance(ahead) < 1e-4, "{at}");
        assert!(body(&app, gauze).is_none(), "what is in a pack has no body");
        let inside = app.world().resource::<Items>().get(gauze).unwrap().loc;
        assert!(matches!(
            inside,
            Location::Cell(Grid::Pack { item, .. }, ..) if item == pack
        ));
        let world = app.world_mut();
        assert_eq!(world.query::<&WorldItem>().iter(world).count(), 2);
    }
}
