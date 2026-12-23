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
/// How the thing is turned for its picture, degrees: a little to one
/// side and tipped towards the camera.
const YAW: f32 = -24.0;
const PITCH: f32 = 14.0;
/// Pixels along the longer side of a picture.
const LONG_SIDE: f32 = 512.0;
/// The share of the picture the thing fills.
const FILL: f32 = 0.96;
/// Frames drawn with everything loaded before the picture is kept.
const SETTLE_FRAMES: u32 = 4;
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
    queue: VecDeque<String>,
    job: Option<Job>,
    lamps: Vec<Entity>,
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
    let mut scenes: Vec<&str> = defs
        .iter()
        .flat_map(|(_, def)| {
            let finishes = def.finishes.len().max(1) as u8;
            let poses = def.poses.len() as u8;
            (0..finishes)
                .flat_map(move |finish| (0..=poses).map(move |pose| (finish, pose)))
                .filter(|(finish, _)| def.finishes.get(*finish as usize).is_none_or(|f| f.present))
                .map(|(finish, pose)| def.models(finish, pose).inventory.as_str())
        })
        .collect();
    scenes.sort_unstable();
    scenes.dedup();
    for scene in scenes {
        if !thumbs.made.contains_key(scene) && !thumbs.queue.iter().any(|queued| queued == scene) {
            thumbs.queue.push_back(scene.to_owned());
        }
    }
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
        let Some(scene) = thumbs.queue.pop_front() else {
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
        let at = studio::turned(STAND, bounds.centre(), YAW.to_radians(), PITCH.to_radians());
        let seen = seen_size(&bounds, at.rotation).max(Vec2::splat(1e-3)) / FILL;
        let pixels = (seen / seen.max_element() * LONG_SIDE).round().as_uvec2();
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
    if job.settled < SETTLE_FRAMES && job.waited < GIVE_UP_FRAMES {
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
    if thumbs.queue.is_empty() {
        for lamp in thumbs.lamps.drain(..) {
            commands.entity(lamp).despawn();
        }
    }
}
