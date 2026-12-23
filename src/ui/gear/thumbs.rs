/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Item pictures: each scene an item can show in the inventory (one for
//! every definition, finish and pose) is drawn once in the studio
//! (`render::studio`) and kept. They are made one at a time, starting when
//! the game does, so the Gear screen opens with its pictures there.

use std::collections::{HashMap, VecDeque};

use bevy::{camera::visibility::RenderLayers, prelude::*};

use crate::{
    app::AppState,
    character::materials::BoundTextures,
    inventory::{Definitions, defs::Bounds, scene::item_scene},
    render::studio,
};

/// The stand pictures are taken on.
const STAND: u8 = 0;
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
}

struct Job {
    scene: String,
    subject: Entity,
    camera: Entity,
    settled: u32,
    waited: u32,
}

/// The pictures made and being made, by scene path.
#[derive(Resource, Default)]
pub struct Thumbs {
    made: HashMap<String, Thumb>,
    /// Scenes to draw, each with the cells its item takes.
    queue: VecDeque<(String, (u8, u8))>,
    job: Option<Job>,
    lamps: Vec<Entity>,
    /// Pictures finished so far.
    finished: u32,
}

impl Thumbs {
    /// The picture of a scene, once it is made.
    pub fn of(&self, scene: &str) -> Option<&Thumb> {
        self.made.get(scene).filter(|thumb| thumb.ready)
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Thumbs>()
        .add_systems(OnEnter(AppState::InGame), queue_all)
        .add_systems(
            Update,
            make.run_if(|thumbs: Res<Thumbs>| thumbs.job.is_some() || !thumbs.queue.is_empty()),
        );
}

fn queue_all(defs: Res<Definitions>, mut thumbs: ResMut<Thumbs>) {
    let mut scenes: Vec<(&str, (u8, u8))> = defs
        .iter()
        .flat_map(|(_, def)| {
            let finishes = def.finishes.len().max(1) as u8;
            let poses = def.poses.len() as u8;
            (0..finishes)
                .flat_map(move |finish| (0..=poses).map(move |pose| (finish, pose)))
                .filter(|(finish, _)| def.finishes.get(*finish as usize).is_none_or(|f| f.present))
                .map(|(finish, pose)| {
                    (
                        def.models(finish, pose).inventory.as_str(),
                        def.size_in(pose),
                    )
                })
        })
        .collect();
    scenes.sort_unstable();
    scenes.dedup();
    for (scene, cells) in scenes {
        if !thumbs.made.contains_key(scene) && !thumbs.queue.iter().any(|queued| queued.0 == scene)
        {
            thumbs.queue.push_back((scene.to_owned(), cells));
        }
    }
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
    defs: Res<Definitions>,
    asset_server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    children: Query<&Children>,
    meshes: Query<(), (With<Mesh3d>, Without<RenderLayers>)>,
    drawn: Query<(), (With<Mesh3d>, With<RenderLayers>)>,
    bound: Query<&BoundTextures>,
) {
    let thumbs = &mut *thumbs;
    let Some(job) = &mut thumbs.job else {
        let Some((scene, cells)) = thumbs.queue.pop_front() else {
            return;
        };
        let Some(bounds) = defs.bounds(&scene) else {
            error!("gear: no bounds for {scene}; it has no picture");
            return;
        };
        if thumbs.lamps.is_empty() {
            thumbs.lamps = studio::lamps()
                .into_iter()
                .map(|lamp| commands.spawn(lamp).id())
                .collect();
        }
        let at = studio::turned(STAND, bounds.centre(), pose(&bounds, cells));
        let seen = seen_size(&bounds, at.rotation).max(Vec2::splat(1e-3)) / FILL;
        let long_side = PIXELS_PER_CELL * f32::from(cells.0.max(cells.1));
        let pixels = (seen / seen.max_element() * long_side).round().as_uvec2();
        let image = images.add(studio::picture(pixels));
        let subject = commands.spawn(item_scene(&scene, at)).id();
        let camera = commands
            .spawn(studio::camera(STAND, image.clone(), seen.x, seen.y))
            .id();
        thumbs.made.insert(
            scene.clone(),
            Thumb {
                image,
                aspect: seen.x / seen.y,
                ready: false,
            },
        );
        thumbs.job = Some(Job {
            scene,
            subject,
            camera,
            settled: 0,
            waited: 0,
        });
        return;
    };

    // Whatever the scene has brought so far goes onto the studio's layer.
    let mut any = false;
    for entity in children.iter_descendants(job.subject) {
        if meshes.contains(entity) {
            commands.entity(entity).insert(studio::layers());
        }
        any |= drawn.contains(entity);
    }
    let loaded = bound.get(job.subject).is_ok_and(|bound| {
        bound
            .0
            .iter()
            .all(|map| asset_server.is_loaded_with_dependencies(map))
    });
    job.waited += 1;
    job.settled = if any && loaded { job.settled + 1 } else { 0 };
    let settle = if thumbs.finished == 0 {
        FIRST_SETTLE_FRAMES
    } else {
        SETTLE_FRAMES
    };
    if job.settled < settle && job.waited < GIVE_UP_FRAMES {
        return;
    }
    if job.waited >= GIVE_UP_FRAMES {
        warn!("gear: the picture of {} was kept unfinished", job.scene);
    }
    commands.entity(job.subject).despawn();
    commands.entity(job.camera).despawn();
    if let Some(thumb) = thumbs.made.get_mut(&job.scene) {
        thumb.ready = true;
    }
    thumbs.job = None;
    thumbs.finished += 1;
    if thumbs.queue.is_empty() {
        for lamp in thumbs.lamps.drain(..) {
            commands.entity(lamp).despawn();
        }
    }
}
