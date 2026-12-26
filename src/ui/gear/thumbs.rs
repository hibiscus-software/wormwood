/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Item pictures: each scene an item can show in the inventory (one for
//! every definition, finish and pose) is drawn once in the studio
//! (`render::studio`) and kept. They are made a few at a time, each on a
//! stand of its own, starting when the game does, so the Gear screen
//! opens with its pictures there.
//!
//! What is put together from parts (a weapon, a loose part, a group) is
//! drawn from its tree as it is (`inventory::model`), side-on with its
//! muzzle to the left, and drawn again when a part goes on or comes off
//! or one of its states changes. Those pictures are kept by a key made
//! of the parts and their states, so two rifles built alike share one.
//! They go before the pictures still to be made of things nobody is
//! looking at, and the last of them that nothing looks like any more
//! are kept, so a part put back or a window opened again has its
//! picture at once.

use std::collections::{HashMap, HashSet, VecDeque};

use bevy::{camera::visibility::RenderLayers, prelude::*};

use crate::{
    app::AppState,
    character::materials::BoundTextures,
    inventory::{
        Definitions, Items,
        defs::Bounds,
        instance::{Instance, ItemId, Location},
        model::{PartModel, Spec, assembly},
        scene::{Hidden, item_scene},
    },
    render::studio,
};

/// The stands pictures are taken on, one picture on each at a time:
/// the first, and those after the inspectors' (1 to 6) and the Modding
/// window's (7).
const STANDS: [u8; 8] = [0, 8, 9, 10, 11, 12, 13, 14];
/// How many pictures of things put together from parts are kept that
/// nothing looks like any more.
const KEEP_PARTS: usize = 96;
/// How the thing is turned once its broadest side faces the camera,
/// degrees: a little to one side and tipped forward, to give it depth.
const YAW: f32 = -18.0;
const PITCH: f32 = 12.0;
/// A thing this many times longer than it is wide is laid from corner to
/// corner of its cells, top left to bottom right, and not tilted.
const STICK: f32 = 4.0;
/// Pixels of picture for each cell the item takes along its longer side:
/// about twice what a cell shows at 1080 lines, so the picture is scaled
/// down by a clean half and not by a factor that makes it shimmer.
const PIXELS_PER_CELL: f32 = 112.0;
/// A side thinner than this share of the next thinnest is a flat thing's
/// edge: its face is turned to the camera.
const FLAT: f32 = 0.6;
/// The share of the picture the thing fills.
const FILL: f32 = 0.96;
/// Frames drawn with everything loaded before the picture is kept. The
/// first picture waits longer: the studio's shaders are compiled while
/// it does, and until they are nothing is drawn.
const SETTLE_FRAMES: u32 = 8;
/// The same for a thing put together from parts: each part is a scene
/// of its own, with materials of its own that are first drawn some
/// frames after they are first seen.
const PARTS_SETTLE_FRAMES: u32 = 45;
const FIRST_SETTLE_FRAMES: u32 = 120;
/// Frames after which a picture is kept as it is: a map that never
/// arrives must not hold up the rest.
const GIVE_UP_FRAMES: u32 = 1200;

/// A picture of a scene.
#[derive(Clone, Debug)]
pub struct Thumb {
    pub image: Handle<Image>,
    /// Width over height.
    pub aspect: f32,
    ready: bool,
    /// Its place in the order the pictures were begun in.
    begun: u32,
}

/// What a picture is of.
enum Subject {
    /// A scene, by its path, with the nodes of it that are hidden, and
    /// whether it is seen from its side as a weapon is.
    Scene(String, Vec<String>, bool),
    /// A thing put together from parts.
    Parts(Spec),
}

/// What the key of a picture of parts begins with: no scene path does.
const PARTS: &str = "parts:";

/// The key of a scene's picture with so many rounds left in it.
fn stepped_key(scene: &str, count: u16) -> String {
    format!("{scene}@{count}")
}

fn parts_key(spec: &Spec, defs: &Definitions) -> String {
    format!("{PARTS}{}", spec.key(defs))
}

struct Job {
    scene: String,
    /// How many scenes the subject is made of.
    scenes: usize,
    /// It is put together from parts.
    parts: bool,
    /// The stand it is on.
    stand: u8,
    subject: Entity,
    camera: Entity,
    settled: u32,
    waited: u32,
}

/// The pictures made and being made, by scene path, or by the key of
/// what they are put together from.
#[derive(Resource, Default)]
pub struct Thumbs {
    made: HashMap<String, Thumb>,
    /// What to draw: its key, what it is and the cells its item takes.
    queue: VecDeque<(String, Subject, (u8, u8))>,
    /// The last finished picture of each thing put together from parts:
    /// it is shown until the one of how it is now is made.
    last: HashMap<ItemId, String>,
    jobs: Vec<Job>,
    /// Pictures begun so far.
    begun: u32,
    /// Pictures of parts asked for besides those of what lies loose: a
    /// part as it would look alone, for the Modding window's cells.
    extra: Vec<(String, Spec, (u8, u8))>,
    lamps: Vec<Entity>,
    /// Pictures finished so far.
    finished: u32,
}

impl Thumbs {
    /// The picture of a scene, once it is made.
    pub fn of(&self, scene: &str) -> Option<&Thumb> {
        self.made.get(scene).filter(|thumb| thumb.ready)
    }

    /// The picture of an instance as it is now.
    pub fn of_item(&self, items: &Items, defs: &Definitions, item: &Instance) -> Option<&Thumb> {
        let def = defs.get(item.def);
        if !def.assembles() {
            // A heap or an open carton with something gone from it has a
            // picture for each step; the whole one stands in until then.
            let (models, _, step) = def.pictured(item);
            let stepped = step.and_then(|count| self.of(&stepped_key(&models.inventory, count)));
            return stepped.or_else(|| self.of(&models.inventory));
        }
        let key = parts_key(&Spec::of(items, defs, item.id), defs);
        self.of(&key).or_else(|| self.of(self.last.get(&item.id)?))
    }

    /// The picture of a thing put together so, if it has been asked for
    /// ([`Thumbs::want`]) and made.
    pub fn of_parts(&self, defs: &Definitions, spec: &Spec) -> Option<&Thumb> {
        self.of(&parts_key(spec, defs))
    }

    /// Whether the pictures asked for besides the loose things' are
    /// those of these specs.
    pub fn wants(&self, defs: &Definitions, specs: &[(Spec, (u8, u8))]) -> bool {
        self.extra.len() == specs.len()
            && self
                .extra
                .iter()
                .zip(specs)
                .all(|((key, ..), (spec, _))| *key == parts_key(spec, defs))
    }

    /// Asks for the pictures of these (each with the cells it takes), in
    /// place of whatever was asked for so before. They are kept while
    /// they are wanted and let go of after.
    pub fn want(&mut self, defs: &Definitions, specs: Vec<(Spec, (u8, u8))>) {
        self.extra = specs
            .into_iter()
            .map(|(spec, cells)| (parts_key(&spec, defs), spec, cells))
            .collect();
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Thumbs>()
        .add_systems(OnEnter(AppState::InGame), queue_all)
        .add_systems(
            Update,
            (
                queue_parts.run_if(
                    in_state(AppState::InGame)
                        .and_then(resource_changed::<Items>.or_eager(resource_changed::<Thumbs>)),
                ),
                make.run_if(|thumbs: Res<Thumbs>| {
                    !thumbs.jobs.is_empty() || !thumbs.queue.is_empty()
                }),
            )
                .chain(),
        );
}

/// Asks for the picture of everything put together from parts that has
/// none as it is now, and lets go of the pictures nothing looks like any
/// more.
fn queue_parts(
    items: Res<Items>,
    defs: Res<Definitions>,
    mut thumbs: ResMut<Thumbs>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut wanted: HashSet<String> = HashSet::new();
    let mut ask: Vec<(String, Spec, (u8, u8))> = Vec::new();
    let mut ready: Vec<(ItemId, String)> = Vec::new();
    let loose = items.iter().filter(|item| {
        defs.get(item.def).assembles() && !matches!(item.loc, Location::Fitted { .. })
    });
    for item in loose {
        let spec = Spec::of(&items, &defs, item.id);
        let key = parts_key(&spec, &defs);
        match thumbs.made.get(&key) {
            Some(thumb) if thumb.ready => {
                if thumbs.last.get(&item.id) != Some(&key) {
                    ready.push((item.id, key.clone()));
                }
            }
            Some(_) => {}
            None if wanted.contains(&key) => {}
            None => ask.push((key.clone(), spec, items.size(&defs, item.id))),
        }
        wanted.insert(key);
    }
    // A heap with rounds gone, an open carton part emptied: a picture
    // for each step there is one of, made when it is first seen.
    let mut steps: Vec<(String, Subject, (u8, u8))> = Vec::new();
    for item in items.iter() {
        let def = defs.get(item.def);
        let (models, hidden, Some(count)) = def.pictured(item) else {
            continue;
        };
        let key = stepped_key(&models.inventory, count);
        let known = thumbs.made.contains_key(&key)
            || thumbs.queue.iter().any(|(other, ..)| *other == key)
            || steps.iter().any(|(other, ..)| *other == key);
        if !known {
            let subject = Subject::Scene(models.inventory.clone(), hidden, false);
            steps.push((key, subject, items.size(&defs, item.id)));
        }
    }
    for step in steps {
        thumbs.queue.push_front(step);
    }
    for (key, spec, cells) in &thumbs.extra {
        if !thumbs.made.contains_key(key) && !wanted.contains(key) {
            ask.push((key.clone(), spec.clone(), *cells));
        }
        wanted.insert(key.clone());
    }
    let queued =
        |thumbs: &Thumbs, key: &String| thumbs.queue.iter().any(|(other, ..)| other == key);
    let ask: Vec<_> = ask
        .into_iter()
        .filter(|(key, ..)| !queued(&thumbs, key))
        .collect();
    // What nothing looks like any more is kept for when something does
    // again, the latest of it; the rest goes, the oldest first.
    let mut stale: Vec<(u32, String)> = thumbs
        .made
        .iter()
        .filter(|(key, _)| key.starts_with(PARTS) && !wanted.contains(*key))
        .filter(|(key, _)| !thumbs.jobs.iter().any(|job| job.scene == **key))
        .filter(|(key, _)| !thumbs.last.values().any(|last| last == *key) || !ready.is_empty())
        .map(|(key, thumb)| (thumb.begun, key.clone()))
        .collect();
    stale.sort_unstable();
    stale.truncate(stale.len().saturating_sub(KEEP_PARTS));
    let stale: Vec<String> = stale.into_iter().map(|(_, key)| key).collect();
    let gone = thumbs.last.keys().any(|id| items.get(*id).is_none());
    let unasked = thumbs
        .queue
        .iter()
        .any(|(key, subject, _)| matches!(subject, Subject::Parts(_)) && !wanted.contains(key));
    if ask.is_empty() && ready.is_empty() && stale.is_empty() && !gone && !unasked {
        return;
    }
    let thumbs = &mut *thumbs;
    thumbs.last.retain(|id, _| items.get(*id).is_some());
    thumbs.last.extend(ready);
    thumbs
        .queue
        .retain(|(key, subject, _)| matches!(subject, Subject::Scene(..)) || wanted.contains(key));
    // Asked for because something shows them now: before the pictures
    // of everything else there is.
    for (key, spec, cells) in ask.into_iter().rev() {
        thumbs.queue.push_front((key, Subject::Parts(spec), cells));
    }
    for key in stale {
        if thumbs.last.values().any(|last| *last == key) {
            continue;
        }
        if let Some(thumb) = thumbs.made.remove(&key) {
            images.remove(&thumb.image);
        }
    }
}

fn queue_all(defs: Res<Definitions>, mut thumbs: ResMut<Thumbs>) {
    // What is put together from parts is drawn as it is, when there is
    // one of it (`queue_parts`).
    let mut scenes: Vec<(&str, (u8, u8), bool)> = defs
        .iter()
        .filter(|(_, def)| !def.assembles())
        .flat_map(|(_, def)| {
            let finishes = def.finishes.len().max(1) as u8;
            let poses = def.poses.len() as u8;
            // A round's heap and a carton's open state besides.
            let more = def
                .ammo
                .iter()
                .map(|ammo| &ammo.pile)
                .chain(def.carton.iter().map(|carton| &carton.open))
                .map(|models| (models.inventory.as_str(), def.size, false));
            (0..finishes)
                .flat_map(move |finish| (0..=poses).map(move |pose| (finish, pose)))
                .filter(|(finish, _)| def.finishes.get(*finish as usize).is_none_or(|f| f.present))
                .map(|(finish, pose)| {
                    (
                        def.models(finish, pose).inventory.as_str(),
                        def.size_in(pose),
                        def.side_on,
                    )
                })
                .chain(more)
        })
        .collect();
    scenes.sort_unstable();
    scenes.dedup();
    for (scene, cells, side_on) in scenes {
        if !thumbs.made.contains_key(scene) && !thumbs.queue.iter().any(|queued| queued.0 == scene)
        {
            let subject = Subject::Scene(scene.to_owned(), Vec::new(), side_on);
            thumbs.queue.push_back((scene.to_owned(), subject, cells));
        }
    }
}

/// How a thing put together from parts is turned for its picture: seen
/// from its left side, so its muzzle (the model's -Z) points to the left
/// of its cells, its stock to the right and its grip down. It is turned,
/// never mirrored: what is engraved on it reads the right way round.
/// The same turn for one scene that asks for it (a single round).
fn side_on_turn() -> Quat {
    side_on()
}

pub fn side_on() -> Quat {
    Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)
}

/// How a thing is turned for its picture: its broadest side to the
/// camera (a packet lying flat shows its face, not its edge), then either
/// laid along the diagonal of its cells if it is a stick, or stood the way
/// its cells run and tilted a little.
fn pose(bounds: &Bounds, cells: (u8, u8)) -> Quat {
    let facing = facing(bounds.size());
    let seen = seen_size(bounds, facing);
    pose_seen(seen, facing, cells)
}

/// The turn that brings a thing's broadest side to the camera. Only a
/// thing that is really flat is turned: a roll or a pack is seen from
/// its front, as it stands.
pub fn facing(size: Vec3) -> Quat {
    use std::f32::consts::FRAC_PI_2;
    if size.y <= FLAT * size.x.min(size.z) {
        // Lying flat: its top comes round to the camera.
        Quat::from_rotation_x(FRAC_PI_2)
    } else if size.x <= FLAT * size.y.min(size.z) {
        Quat::from_rotation_y(-FRAC_PI_2)
    } else {
        Quat::IDENTITY
    }
}

fn pose_seen(seen: Vec2, facing: Quat, cells: (u8, u8)) -> Quat {
    use std::f32::consts::FRAC_PI_2;
    let (long, short) = (seen.max_element(), seen.min_element().max(1e-4));
    let upright = if seen.y > seen.x { FRAC_PI_2 } else { 0.0 };
    let (wide, tall) = (f32::from(cells.0), f32::from(cells.1));
    if long / short >= STICK {
        // From the top left corner down to the bottom right.
        let slant = -tall.atan2(wide);
        return Quat::from_rotation_z(slant - upright) * facing;
    }
    // Stood the way the cells run, where the two disagree.
    let turn = if (tall > wide && seen.x > seen.y * 1.2) || (wide > tall && seen.y > seen.x * 1.2) {
        FRAC_PI_2
    } else {
        0.0
    };
    Quat::from_rotation_x(PITCH.to_radians())
        * Quat::from_rotation_y(YAW.to_radians())
        * Quat::from_rotation_z(turn)
        * facing
}

/// How wide and high a box looks from the front once turned.
fn seen_size(bounds: &Bounds, rotation: Quat) -> Vec2 {
    let half = bounds.size() * 0.5;
    let mut most = Vec2::ZERO;
    for corner in 0..8 {
        let sign = Vec3::new(
            if corner & 1 == 0 { -1.0 } else { 1.0 },
            if corner & 2 == 0 { -1.0 } else { 1.0 },
            if corner & 4 == 0 { -1.0 } else { 1.0 },
        );
        most = most.max((rotation * (half * sign)).truncate().abs());
    }
    most * 2.0
}

#[allow(clippy::too_many_arguments)]
fn make(
    mut commands: Commands,
    mut thumbs: ResMut<Thumbs>,
    (defs, studio_room): (Res<Definitions>, Res<studio::Studio>),
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    children: Query<&Children>,
    meshes: Query<(), (With<Mesh3d>, Without<RenderLayers>)>,
    drawn: Query<(), (With<Mesh3d>, With<RenderLayers>)>,
    bound: Query<&BoundTextures>,
    models: Query<&PartModel>,
) {
    let thumbs = &mut *thumbs;
    // A picture is begun on each stand that is free.
    while let Some(stand) = STANDS
        .into_iter()
        .find(|stand| !thumbs.jobs.iter().any(|job| job.stand == *stand))
    {
        let Some((scene, what, cells)) = thumbs.queue.pop_front() else {
            break;
        };
        let (bounds, turn) = match &what {
            Subject::Scene(path, _, side_on) => {
                let bounds = defs.bounds(path);
                let turn = |bounds: Bounds| {
                    if *side_on {
                        side_on_turn()
                    } else {
                        pose(&bounds, cells)
                    }
                };
                (bounds, bounds.map(turn))
            }
            Subject::Parts(spec) => (spec.bounds(&defs), Some(side_on())),
        };
        let (Some(bounds), Some(turn)) = (bounds, turn) else {
            error!("gear: no bounds for {scene}; it has no picture");
            continue;
        };
        if thumbs.lamps.is_empty() {
            thumbs.lamps = studio::lamps()
                .into_iter()
                .map(|lamp| commands.spawn(lamp).id())
                .collect();
        }
        let at = studio::turned(stand, bounds.centre(), turn);
        let seen = seen_size(&bounds, at.rotation).max(Vec2::splat(1e-3)) / FILL;
        let long_side = PIXELS_PER_CELL * f32::from(cells.0.max(cells.1));
        let pixels = (seen / seen.max_element() * long_side).round().as_uvec2();
        let image = images.add(studio::picture(pixels));
        let parts = matches!(what, Subject::Parts(_));
        let (subject, scenes) = match what {
            Subject::Scene(path, hidden, _) => (
                commands.spawn((item_scene(&path, at), Hidden(hidden))).id(),
                1,
            ),
            Subject::Parts(spec) => {
                let scenes = spec.parts.len();
                (commands.spawn(assembly(spec, None, at)).id(), scenes)
            }
        };
        let camera = commands
            .spawn(studio::camera(
                &studio_room,
                stand,
                image.clone(),
                seen.x,
                seen.y,
            ))
            .id();
        thumbs.made.insert(
            scene.clone(),
            Thumb {
                image,
                aspect: seen.x / seen.y,
                ready: false,
                begun: thumbs.begun,
            },
        );
        thumbs.begun += 1;
        thumbs.jobs.push(Job {
            scene,
            scenes,
            parts,
            stand,
            subject,
            camera,
            settled: 0,
            waited: 0,
        });
    }

    let first = thumbs.finished == 0;
    let mut done: Vec<String> = Vec::new();
    for job in &mut thumbs.jobs {
        // Whatever the scene has brought so far goes onto the studio's layer.
        let mut any = false;
        let mut late = false;
        for entity in children.iter_descendants(job.subject) {
            if meshes.contains(entity) {
                commands.entity(entity).insert(studio::layers());
                late = true;
            }
            any |= drawn.contains(entity);
        }
        // Put together from parts, every part's scene is there, with
        // something of it drawn, and its nodes are where they stay: a part
        // that comes after the others must not be left out of the picture.
        let whole = !job.parts || {
            let parts: Vec<Entity> = children
                .get(job.subject)
                .into_iter()
                .flatten()
                .copied()
                .filter(|part| models.contains(*part))
                .collect();
            parts.len() >= job.scenes
                && parts.iter().all(|part| {
                    models.get(*part).is_ok_and(PartModel::settled)
                        && children
                            .iter_descendants(*part)
                            .any(|entity| drawn.contains(entity))
                })
        };
        // Every scene of the subject has its maps, and they have arrived.
        let scenes: Vec<&BoundTextures> = std::iter::once(job.subject)
            .chain(children.iter_descendants(job.subject))
            .filter_map(|entity| bound.get(entity).ok())
            .collect();
        let loaded = scenes.len() >= job.scenes
            && scenes.iter().all(|bound| {
                bound
                    .0
                    .iter()
                    .all(|map| asset_server.is_loaded_with_dependencies(map))
            });
        job.waited += 1;
        job.settled = if any && loaded && whole && !late {
            job.settled + 1
        } else {
            0
        };
        let settle = if first {
            FIRST_SETTLE_FRAMES
        } else if job.parts {
            PARTS_SETTLE_FRAMES
        } else {
            SETTLE_FRAMES
        };
        if job.settled < settle && job.waited < GIVE_UP_FRAMES {
            continue;
        }
        if job.waited >= GIVE_UP_FRAMES {
            warn!("gear: the picture of {} was kept unfinished", job.scene);
        }
        commands.entity(job.subject).despawn();
        commands.entity(job.camera).despawn();
        done.push(job.scene.clone());
    }
    for scene in done {
        if let Some(thumb) = thumbs.made.get_mut(&scene) {
            thumb.ready = true;
        }
        thumbs.jobs.retain(|job| job.scene != scene);
        thumbs.finished += 1;
    }
    if thumbs.queue.is_empty() && thumbs.jobs.is_empty() {
        for lamp in thumbs.lamps.drain(..) {
            commands.entity(lamp).despawn();
        }
    }
}
