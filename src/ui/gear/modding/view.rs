/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Modding window's view of the weapon: how it is framed, where a
//! point of it is drawn, and the stand in the studio it is drawn on.
//!
//! The weapon is put together by the same builder as everywhere
//! (`inventory::model`), drawn orthographically from its left side with
//! its muzzle to the left, and turned in front of a camera that stands
//! still. Where a point of it comes to lie in the view is worked out
//! here by the same turn and the same scale the camera is given
//! ([`Frame`]), with no camera asked: so the lines can be checked in a
//! test, and a line's end is on its point in the very frame the weapon
//! is turned.

use bevy::{camera::visibility::RenderLayers, math::Affine3A, prelude::*};

use super::{
    super::{Gear, thumbs},
    floating::{Obstacle, Seen, VIEW},
};
use crate::{
    inventory::{
        Definitions,
        defs::{Anchor, Bounds, ItemDef},
        instance::ItemId,
        model::{Assembly, Placed, Spec, assembly},
    },
    render::studio,
};

/// The stand the weapon is on: after the pictures' and the inspectors'.
pub(super) const STAND: u8 = 7;
/// The picture the camera draws into (README: 1260 by 840).
const PICTURE: UVec2 = UVec2::new(1260, 840);
/// Half the height of the view, metres, that a weapon is never framed
/// closer than before it is enlarged: a rifle side-on fills the width.
const WEAPON_HALF: f32 = 0.344;
/// The room left round the weapon when it is fitted to the view.
const MARGIN: f32 = 1.12;
/// The longest a piece of the outline is, metres.
const SLICE: f32 = 0.05;
/// Frames the weapon is drawn before its picture is shown.
const SETTLE_FRAMES: u32 = 3;

/// How the weapon is framed: turned, about its middle, with so much of
/// it in the height of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub rotation: Quat,
    pub centre: Vec3,
    /// Half the height of the view, metres.
    pub half: f32,
}

fn corners(bounds: &Bounds) -> [Vec3; 8] {
    std::array::from_fn(|corner| {
        Vec3::new(
            if corner & 1 == 0 {
                bounds.min.x
            } else {
                bounds.max.x
            },
            if corner & 2 == 0 {
                bounds.min.y
            } else {
                bounds.max.y
            },
            if corner & 4 == 0 {
                bounds.min.z
            } else {
                bounds.max.z
            },
        )
    })
}

impl Frame {
    /// The frame of a thing that fills `bounds`, seen so. It is fitted
    /// to the view however it is turned, and then enlarged.
    pub fn of(bounds: &Bounds, seen: Seen, weapon: bool) -> Self {
        let rotation =
            Quat::from_rotation_x(seen.pitch) * Quat::from_rotation_y(seen.yaw) * thumbs::side_on();
        let centre = bounds.centre();
        let mut most = Vec2::ZERO;
        for corner in corners(bounds) {
            most = most.max((rotation * (corner - centre)).truncate().abs());
        }
        let fit = most.y.max(most.x * VIEW.y / VIEW.x) * MARGIN;
        let least = if weapon { WEAPON_HALF } else { 0.02 };
        Self {
            rotation,
            centre,
            half: fit.max(least) / seen.zoom.max(1e-3),
        }
    }

    /// Where a point of the thing (in its root's space) is drawn in the
    /// view, pixels from its top left.
    pub fn project(&self, point: Vec3) -> Vec2 {
        let turned = self.rotation * (point - self.centre);
        let scale = VIEW.y * 0.5 / self.half;
        Vec2::new(
            VIEW.x * 0.5 + turned.x * scale,
            VIEW.y * 0.5 - turned.y * scale,
        )
    }

    /// Whether something that faces `normal` (in the root's space) is
    /// turned away from the eye.
    pub fn away(&self, normal: Vec3) -> bool {
        (self.rotation * normal).z < 0.0
    }

    /// The width and height of the view, metres.
    pub(super) fn size(&self) -> Vec2 {
        Vec2::new(self.half * 2.0 * VIEW.x / VIEW.y, self.half * 2.0)
    }

    pub(super) fn place(&self) -> Transform {
        studio::turned(STAND, self.centre, self.rotation)
    }
}

/// Where an anchor of a part is, and the way its near side faces, in the
/// space of the root.
pub fn anchor(defs: &Definitions, def: &ItemDef, placed: &Placed, anchor: &Anchor) -> (Vec3, Vec3) {
    let node = anchor.node.as_ref().and_then(|name| {
        let rig = defs.rig_of(def)?;
        Some(rig.world(placed.pose.as_ref()?)[rig.node(name)?])
    });
    let at = placed.at * node.unwrap_or(Affine3A::IDENTITY);
    (
        at.transform_point3(Vec3::from(anchor.position)),
        at.transform_vector3(Vec3::NEG_X),
    )
}

/// The outline of what a spec shows, as it is drawn: the box of every
/// mesh, cut into short pieces along its length, each piece's corners
/// drawn and boxed. The cells are kept off these.
pub fn outline(spec: &Spec, defs: &Definitions, places: &[Placed], frame: &Frame) -> Vec<Obstacle> {
    let mut pieces = Vec::new();
    for (part, placed) in spec.parts.iter().zip(places) {
        let def = defs.get(part.def);
        let boxes = match (defs.rig_of(def), &placed.pose) {
            (Some(rig), Some(pose)) => rig.boxes(pose, &placed.hidden),
            _ => defs
                .bounds(&def.models.inventory)
                .map(|bounds| (bounds, Affine3A::IDENTITY))
                .into_iter()
                .collect(),
        };
        for (bounds, node) in boxes {
            let at = placed.at * node;
            let size = bounds.size();
            let axis = if size.x >= size.y && size.x >= size.z {
                0
            } else if size.y >= size.z {
                1
            } else {
                2
            };
            let count = (size[axis] / SLICE).ceil().clamp(1.0, 64.0) as usize;
            for slice in 0..count {
                let mut piece = bounds;
                let step = size[axis] / count as f32;
                piece.min[axis] = bounds.min[axis] + step * slice as f32;
                piece.max[axis] = piece.min[axis] + step;
                let mut min = Vec2::splat(f32::INFINITY);
                let mut max = Vec2::splat(f32::NEG_INFINITY);
                for corner in corners(&piece) {
                    let drawn = frame.project(at.transform_point3(corner));
                    min = min.min(drawn);
                    max = max.max(drawn);
                }
                pieces.push(Obstacle { min, max });
            }
        }
    }
    pieces
}

struct Shown {
    root: ItemId,
    subject: Entity,
    camera: Entity,
    image: Handle<Image>,
    /// Frames it has been drawn.
    drawn: u32,
}

/// The weapon on its stand, while the window is open.
#[derive(Resource, Default)]
pub struct Stage {
    shown: Option<Shown>,
}

impl Stage {
    /// The live picture, once the weapon has been drawn.
    pub fn picture(&self, root: ItemId) -> Option<Handle<Image>> {
        self.shown
            .as_ref()
            .filter(|shown| shown.root == root && shown.drawn >= SETTLE_FRAMES)
            .map(|shown| shown.image.clone())
    }
}

/// Keeps the stand as the window wants it: the weapon as it is shown
/// (with what a list's row would change), turned and framed; nothing
/// while the window is shut. The lamps are the inspectors'
/// (`inspect::show`), which are lit while this window is open too.
#[allow(clippy::too_many_arguments)]
pub(super) fn show(
    mut commands: Commands,
    gear: Res<Gear>,
    mut stage: ResMut<Stage>,
    room: Res<studio::Studio>,
    mut images: ResMut<Assets<Image>>,
    children: Query<&Children>,
    bare: Query<(), (With<Mesh3d>, Without<RenderLayers>)>,
    lit: Query<(), (With<Mesh3d>, With<RenderLayers>)>,
    mut subjects: Query<(&mut Assembly, &mut Transform)>,
    mut projections: Query<&mut Projection>,
) {
    let wanted = gear
        .modding
        .as_ref()
        .filter(|_| gear.open)
        .and_then(|modding| Some((modding.root, modding.staged()?)));
    if let Some(shown) = &stage.shown
        && wanted.is_none_or(|(root, _)| root != shown.root)
        && let Some(shown) = stage.shown.take()
    {
        commands.entity(shown.subject).despawn();
        commands.entity(shown.camera).despawn();
        images.remove(&shown.image);
    }
    let Some((root, (spec, frame))) = wanted else {
        return;
    };
    let size = frame.size();
    let shown = stage.shown.get_or_insert_with(|| {
        let image = images.add(studio::picture(PICTURE));
        let camera = studio::camera(&room, STAND, image.clone(), size.x, size.y);
        Shown {
            root,
            // It follows nothing: the window says what it shows, which
            // is not always what the weapon is.
            subject: commands
                .spawn(assembly(spec.clone(), None, frame.place()))
                .id(),
            camera: commands.spawn(camera).id(),
            image,
            drawn: 0,
        }
    });
    if let Ok(mut projection) = projections.get_mut(shown.camera) {
        *projection = studio::projection(size.x, size.y);
    }
    if let Ok((mut assembly, mut place)) = subjects.get_mut(shown.subject) {
        if assembly.spec != *spec {
            assembly.spec = spec.clone();
        }
        *place = frame.place();
    }
    let mut any = false;
    for entity in children.iter_descendants(shown.subject) {
        if bare.contains(entity) {
            commands.entity(entity).insert(studio::layers());
        }
        any |= lit.contains(entity);
    }
    shown.drawn = if any { shown.drawn + 1 } else { 0 };
}
