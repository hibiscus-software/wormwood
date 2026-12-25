/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A character's joints as a pose that can be read and changed, for the
//! layers that work on a pose after the clips are on it
//! (`character::procedural`, `character::ik`).
//!
//! Everything is in the character's own space: metres, +Y up, facing +Z,
//! its left along +X, the point under its feet at the origin. The layers
//! are written against [`Joints`], not against entities, so the same code
//! poses a character in the game ([`BodyJoints`]) and a body read from its
//! file in a test.

#![expect(
    dead_code,
    reason = "the aim and the solvers of handoff 12 use the rest"
)]

use bevy::{math::Affine3A, prelude::*};

use super::{Bone, CharacterSkeleton};

/// The joints of a character in a pose.
pub trait Joints {
    /// A joint in its parent's space.
    fn local(&self, bone: Bone) -> Option<Transform>;

    fn set_local(&mut self, bone: Bone, local: Transform);

    /// The space the root joint is in, in the character's own: whatever
    /// lies between the character and its skeleton.
    fn root(&self) -> Affine3A;

    /// A joint in the character's own space.
    fn placed(&self, bone: Bone) -> Option<Affine3A> {
        let mut placed = Affine3A::IDENTITY;
        let mut at = Some(bone);
        while let Some(bone) = at {
            placed = self.local(bone)?.compute_affine() * placed;
            at = bone.parent();
        }
        Some(self.root() * placed)
    }

    /// Where a joint is, in the character's own space.
    fn position(&self, bone: Bone) -> Option<Vec3> {
        Some(self.placed(bone)?.translation.into())
    }

    /// How a joint is turned, in the character's own space.
    fn rotation(&self, bone: Bone) -> Option<Quat> {
        Some(self.placed(bone)?.to_scale_rotation_translation().1)
    }

    /// The space a joint is in (its parent's), in the character's own.
    fn frame(&self, bone: Bone) -> Option<Affine3A> {
        match bone.parent() {
            Some(parent) => self.placed(parent),
            None => Some(self.root()),
        }
    }

    /// Turns a joint, and all that hangs from it, about the joint itself
    /// by a rotation in the character's own space.
    fn turn(&mut self, bone: Bone, turn: Quat) -> Option<()> {
        let (_, frame, _) = self.frame(bone)?.to_scale_rotation_translation();
        let mut local = self.local(bone)?;
        local.rotation = (frame.inverse() * turn * frame * local.rotation).normalize();
        self.set_local(bone, local);
        Some(())
    }

    /// Turns a joint to a rotation in the character's own space.
    fn face(&mut self, bone: Bone, rotation: Quat) -> Option<()> {
        let (_, frame, _) = self.frame(bone)?.to_scale_rotation_translation();
        let mut local = self.local(bone)?;
        local.rotation = (frame.inverse() * rotation).normalize();
        self.set_local(bone, local);
        Some(())
    }

    /// Moves a joint, and all that hangs from it, by a distance in the
    /// character's own space.
    fn shift(&mut self, bone: Bone, by: Vec3) -> Option<()> {
        let frame = self.frame(bone)?;
        let mut local = self.local(bone)?;
        local.translation += frame.inverse().transform_vector3(by);
        self.set_local(bone, local);
        Some(())
    }
}

/// Where an entity is in the space of one of its ancestors: every
/// transform from it up to, and not including, the ancestor's. Nothing if
/// `ancestor` is not above it.
pub fn in_ancestor(
    entity: Entity,
    ancestor: Entity,
    parents: &Query<&ChildOf>,
    transforms: &Query<&mut Transform>,
) -> Option<Affine3A> {
    let mut at = entity;
    let mut placed = Affine3A::IDENTITY;
    while at != ancestor {
        placed = transforms.get(at).ok()?.compute_affine() * placed;
        at = parents.get(at).ok()?.parent();
    }
    Some(placed)
}

/// Where an entity is in the world as its transforms stand now, before
/// they are propagated: every transform from it up to the top.
pub fn in_world(
    entity: Entity,
    parents: &Query<&ChildOf>,
    transforms: &Query<&mut Transform>,
) -> Option<Affine3A> {
    let mut at = entity;
    let mut placed = Affine3A::IDENTITY;
    loop {
        placed = transforms.get(at).ok()?.compute_affine() * placed;
        match parents.get(at) {
            Ok(parent) => at = parent.parent(),
            Err(_) => return Some(placed),
        }
    }
}

/// The joints of a character in the game: its entities' own transforms,
/// as they stand after the clips and before they are propagated.
pub struct BodyJoints<'a, 'w, 's> {
    skeleton: &'a CharacterSkeleton,
    transforms: &'a mut Query<'w, 's, &'static mut Transform>,
    root: Affine3A,
}

impl<'a, 'w, 's> BodyJoints<'a, 'w, 's> {
    /// The joints of `body`; nothing while its skeleton is not whole.
    pub fn new(
        body: Entity,
        skeleton: &'a CharacterSkeleton,
        parents: &Query<&ChildOf>,
        transforms: &'a mut Query<'w, 's, &'static mut Transform>,
    ) -> Option<Self> {
        let pelvis = skeleton.get(Bone::ROOT)?;
        let above = parents.get(pelvis).ok()?.parent();
        let root = in_ancestor(above, body, parents, transforms)?;
        Some(Self {
            skeleton,
            transforms,
            root,
        })
    }
}

impl Joints for BodyJoints<'_, '_, '_> {
    fn local(&self, bone: Bone) -> Option<Transform> {
        self.transforms.get(self.skeleton.get(bone)?).ok().copied()
    }

    fn set_local(&mut self, bone: Bone, local: Transform) {
        let Some(mut transform) = self
            .skeleton
            .get(bone)
            .and_then(|joint| self.transforms.get_mut(joint).ok())
        else {
            return;
        };
        if *transform != local {
            *transform = local;
        }
    }

    fn root(&self) -> Affine3A {
        self.root
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// A few joints in a row, each a metre up from the last.
    struct Stack(HashMap<Bone, Transform>);

    impl Joints for Stack {
        fn local(&self, bone: Bone) -> Option<Transform> {
            self.0.get(&bone).copied()
        }

        fn set_local(&mut self, bone: Bone, local: Transform) {
            self.0.insert(bone, local);
        }

        fn root(&self) -> Affine3A {
            // The skeleton is turned a quarter about +Y under the
            // character and raised.
            Affine3A::from_rotation_translation(
                Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                Vec3::Y,
            )
        }
    }

    fn stack() -> Stack {
        let up = Transform::from_translation(Vec3::Y);
        Stack(HashMap::from([
            (Bone::Pelvis, Transform::IDENTITY),
            (Bone::Spine(1), up),
            (Bone::Spine(2), up),
            (Bone::Spine(3), up),
        ]))
    }

    /// A turn is about the joint, in the character's space, whatever the
    /// spaces between; what is below the joint does not move.
    #[test]
    fn a_turn_is_about_the_joint_in_the_characters_space() {
        let mut joints = stack();
        assert!(
            joints
                .position(Bone::Spine(3))
                .unwrap()
                .distance(Vec3::Y * 4.0)
                < 1e-5
        );
        // A quarter about +Z at the second joint tips what is above it
        // over to -X.
        joints
            .turn(
                Bone::Spine(2),
                Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            )
            .unwrap();
        let top = joints.position(Bone::Spine(3)).unwrap();
        assert!(top.distance(Vec3::new(-1.0, 3.0, 0.0)) < 1e-5, "{top}");
        assert!(
            joints
                .position(Bone::Spine(2))
                .unwrap()
                .distance(Vec3::Y * 3.0)
                < 1e-5
        );
        assert!(
            joints
                .position(Bone::Spine(1))
                .unwrap()
                .distance(Vec3::Y * 2.0)
                < 1e-5
        );
        // Facing a joint somewhere is the same as turning it there.
        let turned = joints.rotation(Bone::Spine(2)).unwrap();
        let mut other = stack();
        other.face(Bone::Spine(2), turned).unwrap();
        assert!(other.position(Bone::Spine(3)).unwrap().distance(top) < 1e-5);
        // A shift is in the character's space too.
        joints.shift(Bone::Pelvis, Vec3::X * 0.5).unwrap();
        let moved = joints.position(Bone::Spine(3)).unwrap();
        assert!(moved.distance(top + Vec3::X * 0.5) < 1e-5, "{moved}");
    }
}
