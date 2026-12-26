/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Detail levels. Each level of a finish is its own scene file, so the
//! trees' way (every level spawned, `VisibilityRange` on each mesh) does
//! not fit: the full-detail jeep alone is 704 mesh entities. One small
//! system chooses the level by the camera's distance and shows that
//! level's scene, spawning it the first time it is wanted.
//!
//! - A level's scene stays once spawned, hidden while another is shown.
//!   The full-detail scene is the exception: it is spawned ahead of need
//!   inside [`KEEP`] times the first changeover distance, so it is there
//!   whenever someone is within that distance, and dropped beyond
//!   [`DROP`] times it.
//! - The level shown changes only when the new one is ready, maps
//!   included, so a vehicle never blinks out.
//! - A level change needs the distance to pass the changeover by
//!   [`BAND`], so a camera standing at one does not flicker.
//! - When a scene arrives its nodes are resolved by name into a
//!   [`LevelRig`], once.

use std::collections::HashMap;

use bevy::{
    light::NotShadowCaster, prelude::*, world_serialization::WorldAssetRoot,
    world_serialization::WorldInstanceReady,
};

use crate::{
    character::materials::{BoundTextures, TextureFolders},
    core::GrassQuality,
    render::MainCamera,
};

use super::{
    Omitted, Vehicle,
    clips::{ClipGraphs, ClipRig},
    definition::{Definitions, LevelShadows, VehicleDef},
};

/// The full-detail scene is spawned inside this many times the first
/// changeover distance, and dropped beyond [`DROP`] times it.
const KEEP: f32 = 1.5;
const DROP: f32 = 2.0;
/// How far past a changeover the distance must go, as a share of it.
const BAND: f32 = 0.03;

/// Choosing, loading and showing levels, in that order.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LevelSystems;

/// Which detail level of a vehicle is shown.
#[derive(Component, Debug)]
pub struct VehicleLod {
    /// The level on screen; none until the first is ready.
    pub shown: Option<usize>,
    /// The level the distance (or `forced`) asks for.
    pub wanted: usize,
    /// Set to hold one level whatever the distance (the debug panel).
    pub forced: Option<usize>,
    /// The scene holder of each level that is spawned.
    holders: Vec<Option<Entity>>,
}

impl VehicleLod {
    pub fn new(levels: usize) -> Self {
        Self {
            shown: None,
            wanted: levels - 1,
            forced: None,
            holders: vec![None; levels],
        }
    }

    /// The scene holder of a level, if it is spawned.
    pub fn holder(&self, level: usize) -> Option<Entity> {
        self.holders.get(level).copied().flatten()
    }
}

/// The holder of one level's scene, a child of its vehicle.
#[derive(Component, Clone, Copy, Debug)]
pub struct VehicleLevel {
    pub level: usize,
}

/// The file a holder waits for.
#[derive(Component)]
struct LevelFile(String);

/// The glTF files asked for so far, by path. A file is only ever loaded
/// whole and its scene taken out of it (decision 0020).
#[derive(Resource, Default)]
pub(super) struct LevelFiles(pub HashMap<String, Handle<Gltf>>);

/// A wheel's nodes in one level's scene, each with its rest rotation.
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelRig {
    pub wheel: Option<(Entity, Quat)>,
    pub steer: Option<(Entity, Quat)>,
    /// Where the wheel node rests, relative to its parent.
    pub rest_at: Vec3,
}

/// The two halves of a damper in one level's scene, upper and lower,
/// each with its rest rotation.
pub type DamperNodes = ((Entity, Quat), (Entity, Quat));

/// The nodes of one spawned level that code reaches for, resolved by name
/// once when the scene is ready. Lists follow the definition's.
#[derive(Component, Debug, Default)]
pub struct LevelRig {
    pub parts: Vec<Option<(Entity, Quat)>>,
    /// Where each part's node rests, relative to its parent: a part that
    /// slides is moved from there.
    pub parts_at: Vec<Vec3>,
    pub wheels: Vec<WheelRig>,
    /// The axle nodes with their rest transforms, where the level has
    /// them.
    pub axles: Vec<Option<(Entity, Transform)>>,
    /// The definition's other nodes, sockets and lights that this level
    /// has, by name.
    pub nodes: HashMap<String, Entity>,
    /// The clips, at the level that has them.
    pub clips: Option<ClipRig>,
    /// The two halves of each damper, upper and lower, with their rest
    /// rotations, where the level has them.
    pub dampers: Vec<Option<DamperNodes>>,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<LevelFiles>()
        .add_observer(level_ready)
        .add_systems(
            Update,
            (choose_levels, load_levels, show_levels)
                .chain()
                .in_set(LevelSystems),
        );
}

/// The level for `distance`, staying on `current` inside the band round a
/// changeover.
pub fn settle(def: &VehicleDef, current: usize, distance: f32) -> usize {
    let coarse = def.level_at(distance * (1.0 - BAND));
    let fine = def.level_at(distance * (1.0 + BAND));
    current.clamp(coarse, fine)
}

fn choose_levels(
    mut commands: Commands,
    defs: Res<Definitions>,
    cameras: Query<&GlobalTransform, With<MainCamera>>,
    mut vehicles: Query<(
        Entity,
        &Vehicle,
        &GlobalTransform,
        &mut VehicleLod,
        Option<&Omitted>,
    )>,
) {
    let Some(eye) = cameras.iter().next().map(GlobalTransform::translation) else {
        return;
    };
    for (entity, vehicle, at, mut lod, without) in &mut vehicles {
        let def = defs.get(vehicle.def);
        let distance = eye.distance(at.translation());
        // One without an option stops before the level that has it in
        // its mesh.
        let levels = def.levels_without(without.map_or(0, |without| without.0));
        let wanted = lod
            .forced
            .unwrap_or_else(|| settle(def, lod.wanted, distance))
            .min(levels - 1);
        if lod.wanted != wanted {
            lod.wanted = wanted;
        }
        let first = def.level_distances.first().copied().unwrap_or(f32::MAX);
        for level in 0..levels {
            let needed = level == wanted || (level == 0 && distance < first * KEEP);
            if needed && lod.holders[level].is_none() {
                let finish = &def.finishes[vehicle.finish];
                let holder = commands
                    .spawn((
                        Name::new(format!("Level {level}")),
                        VehicleLevel { level },
                        LevelFile(finish.levels[level].clone()),
                        TextureFolders(finish.textures.clone()),
                        Transform::default(),
                        Visibility::Hidden,
                        ChildOf(entity),
                    ))
                    .id();
                lod.holders[level] = Some(holder);
            }
        }
        let far = distance > first * DROP;
        if far
            && wanted != 0
            && lod.shown != Some(0)
            && def.levels() > 1
            && let Some(holder) = lod.holders[0].take()
        {
            commands.entity(holder).despawn();
        }
    }
}

/// Gives each holder its scene once its file has arrived.
fn load_levels(
    mut commands: Commands,
    waiting: Query<(Entity, &LevelFile), Without<WorldAssetRoot>>,
    mut files: ResMut<LevelFiles>,
    asset_server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
) {
    for (entity, file) in &waiting {
        let handle = files
            .0
            .entry(file.0.clone())
            .or_insert_with(|| asset_server.load(file.0.clone()));
        let Some(gltf) = gltfs.get(&*handle) else {
            continue;
        };
        match gltf.scenes.first() {
            Some(scene) => {
                commands
                    .entity(entity)
                    .insert(WorldAssetRoot(scene.clone()));
            }
            None => error!("vehicle: {} has no scene", file.0),
        }
    }
}

/// Resolves a level's nodes by name and sets what casts shadows.
#[allow(clippy::too_many_arguments)]
fn level_ready(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    defs: Res<Definitions>,
    detail: Res<GrassQuality>,
    mut clips: ClipGraphs,
    holders: Query<(&VehicleLevel, &ChildOf, &LevelFile)>,
    vehicles: Query<(&Vehicle, Option<&Omitted>)>,
    children: Query<&Children>,
    nodes: Query<(&Name, &Transform), Without<Mesh3d>>,
    meshes: Query<(), With<Mesh3d>>,
    players: Query<(), With<AnimationPlayer>>,
) {
    let Ok((holder, parent, file)) = holders.get(ready.entity) else {
        return;
    };
    let Ok((vehicle, without)) = vehicles.get(parent.parent()) else {
        return;
    };
    let def = defs.get(vehicle.def);
    let without = without.map_or(0, |without| without.0);
    let mut named: HashMap<&str, (Entity, Quat)> = HashMap::new();
    let mut placed: HashMap<&str, Transform> = HashMap::new();
    let mut player = None;
    let casts = match def.shadows.get(holder.level) {
        Some(LevelShadows::Never) => false,
        // As the trees' far level does at that distance (decision 0018).
        Some(LevelShadows::Far) => detail.0.budget().tree_far_shadows,
        Some(LevelShadows::Always) | None => true,
    };
    for entity in children.iter_descendants(ready.entity) {
        if let Ok((name, transform)) = nodes.get(entity) {
            named
                .entry(name.as_str())
                .or_insert((entity, transform.rotation));
            placed.entry(name.as_str()).or_insert(*transform);
        }
        if !casts && meshes.contains(entity) {
            commands.entity(entity).insert(NotShadowCaster);
        }
        if player.is_none() && players.contains(entity) {
            player = Some(entity);
        }
    }
    // What it was spawned without is not drawn, with all below it.
    for (at, option) in def.options.iter().enumerate() {
        if without & (1 << at) == 0 {
            continue;
        }
        for node in &option.nodes {
            if let Some(&(entity, _)) = named.get(node.as_str()) {
                commands.entity(entity).insert(Visibility::Hidden);
            }
        }
    }
    // The full-detail level has every node the definition names; the
    // definitions were checked against the model when they loaded, so a
    // miss here means the scene is not that model.
    let find = |name: &str, kind: &str| {
        let found = named.get(name).copied();
        assert!(
            found.is_some() || holder.level != 0,
            "vehicle {}: the full-detail scene {} has no node {name} ({kind})",
            def.id,
            file.0
        );
        found
    };
    let rig = LevelRig {
        parts: def
            .parts
            .iter()
            .map(|part| find(&part.node, "part"))
            .collect(),
        parts_at: def
            .parts
            .iter()
            .map(|part| {
                placed
                    .get(part.node.as_str())
                    .map_or(Vec3::ZERO, |rest| rest.translation)
            })
            .collect(),
        wheels: def
            .wheels
            .nodes
            .iter()
            .map(|wheel| WheelRig {
                wheel: find(&wheel.node, "wheel"),
                steer: wheel
                    .steer
                    .as_deref()
                    .and_then(|steer| find(steer, "steered hub")),
                rest_at: placed
                    .get(wheel.node.as_str())
                    .map_or(Vec3::ZERO, |rest| rest.translation),
            })
            .collect(),
        axles: def
            .chassis
            .iter()
            .flat_map(|chassis| &chassis.axles)
            .map(|axle| {
                let (entity, _) = find(&axle.node, "axle")?;
                Some((entity, *placed.get(axle.node.as_str())?))
            })
            .collect(),
        nodes: def
            .nodes
            .iter()
            .map(|name| (name, "node"))
            .chain(def.sockets.iter().map(|name| (name, "socket")))
            .chain(def.lights.iter().map(|name| (name, "light")))
            .filter_map(|(name, kind)| Some((name.clone(), find(name, kind)?.0)))
            .collect(),
        dampers: def
            .dampers
            .iter()
            .map(|damper| {
                Some((
                    find(&damper.upper, "damper half")?,
                    find(&damper.lower, "damper half")?,
                ))
            })
            .collect(),
        clips: player.and_then(|player| clips.bind(&mut commands, def, &file.0, player)),
    };
    commands.entity(ready.entity).insert(rig);
}

/// Shows the wanted level once it is ready, and hides the others.
fn show_levels(
    asset_server: Res<AssetServer>,
    mut vehicles: Query<&mut VehicleLod>,
    ready: Query<&BoundTextures, (With<VehicleLevel>, With<LevelRig>)>,
    mut holders: Query<&mut Visibility, With<VehicleLevel>>,
) {
    for mut lod in &mut vehicles {
        if lod.shown == Some(lod.wanted) {
            continue;
        }
        let Some(holder) = lod.holder(lod.wanted) else {
            continue;
        };
        let Ok(maps) = ready.get(holder) else {
            continue;
        };
        if !maps
            .0
            .iter()
            .all(|map| asset_server.is_loaded_with_dependencies(map))
        {
            continue;
        }
        for (level, holder) in lod.holders.iter().enumerate() {
            let Some(mut visibility) = holder.and_then(|holder| holders.get_mut(holder).ok())
            else {
                continue;
            };
            *visibility = if level == lod.wanted {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        lod.shown = Some(lod.wanted);
    }
}
