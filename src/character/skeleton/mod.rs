/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The skeleton by meaning. The joint names of the character files
//! (`tools/metahuman/blender/contract.py`: Unreal's) are written in this
//! file and nowhere else; everything else asks for a [`Bone`].
//!
//! [`CharacterSkeleton`] maps every bone and socket to its entity once a
//! character is whole; [`BodyMeasurements`] holds what the controller and
//! the camera need to know about the body's size.

mod measurements;
mod pose;

use std::collections::HashMap;

use bevy::{math::Affine3A, prelude::*};

pub use measurements::{BodyMeasurements, RestPose};

use super::model::{Assembled, CharacterReady};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const BOTH: [Self; 2] = [Self::Left, Self::Right];

    fn suffix(self) -> &'static str {
        match self {
            Self::Left => "l",
            Self::Right => "r",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Finger {
    Thumb,
    Index,
    Middle,
    Ring,
    Pinky,
}

impl Finger {
    pub const ALL: [Self; 5] = [
        Self::Thumb,
        Self::Index,
        Self::Middle,
        Self::Ring,
        Self::Pinky,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Thumb => "thumb",
            Self::Index => "index",
            Self::Middle => "middle",
            Self::Ring => "ring",
            Self::Pinky => "pinky",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Toe {
    Big,
    Index,
    Middle,
    Ring,
    Little,
}

impl Toe {
    pub const ALL: [Self; 5] = [
        Self::Big,
        Self::Index,
        Self::Middle,
        Self::Ring,
        Self::Little,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Big => "bigtoe",
            Self::Index => "indextoe",
            Self::Middle => "middletoe",
            Self::Ring => "ringtoe",
            Self::Little => "littletoe",
        }
    }
}

/// Where things are attached: empty nodes on joints, on the body's surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Socket {
    /// The crown of the head.
    Crown,
    Back,
    Chest,
    Belt,
    Palm(Side),
    Thigh(Side),
    /// The mount of worn packs, on the upper back.
    Pack,
}

/// A joint or a socket of the character, by what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bone {
    /// The root of the skeleton, which is also the pelvis.
    Pelvis,
    /// The spine from the pelvis up, 1 to [`SPINE_JOINTS`].
    Spine(u8),
    /// The neck from the spine up, 1 to [`NECK_JOINTS`].
    Neck(u8),
    Head,
    Eye(Side),
    Clavicle(Side),
    UpperArm(Side),
    /// Twist joints along a limb segment, 1 to [`TWIST_JOINTS`].
    UpperArmTwist(Side, u8),
    LowerArm(Side),
    LowerArmTwist(Side, u8),
    Hand(Side),
    /// A finger joint from the palm out: 0 is the metacarpal (the thumb
    /// has none), then 1 to 3.
    Finger(Side, Finger, u8),
    Thigh(Side),
    ThighTwist(Side, u8),
    Calf(Side),
    CalfTwist(Side, u8),
    Foot(Side),
    /// The ball of the foot.
    Ball(Side),
    /// A toe joint, 1 or 2.
    Toe(Side, Toe, u8),
    Socket(Socket),
}

pub const SPINE_JOINTS: u8 = 5;
pub const NECK_JOINTS: u8 = 2;
pub const TWIST_JOINTS: u8 = 2;

impl Bone {
    #[cfg_attr(not(test), expect(dead_code, reason = "read by the skeleton view"))]
    pub const ROOT: Self = Self::Pelvis;

    /// The name of the bone's node in a character file.
    pub fn name(self) -> String {
        let sided = |name: &str, side: Side| format!("{name}_{}", side.suffix());
        match self {
            Self::Pelvis => "pelvis".to_owned(),
            Self::Spine(n) => format!("spine_{n:02}"),
            Self::Neck(n) => format!("neck_{n:02}"),
            Self::Head => "head".to_owned(),
            Self::Eye(side) => sided("eye", side),
            Self::Clavicle(side) => sided("clavicle", side),
            Self::UpperArm(side) => sided("upperarm", side),
            Self::UpperArmTwist(side, n) => sided(&format!("upperarm_twist_{n:02}"), side),
            Self::LowerArm(side) => sided("lowerarm", side),
            Self::LowerArmTwist(side, n) => sided(&format!("lowerarm_twist_{n:02}"), side),
            Self::Hand(side) => sided("hand", side),
            Self::Finger(side, finger, 0) => sided(&format!("{}_metacarpal", finger.name()), side),
            Self::Finger(side, finger, n) => sided(&format!("{}_{n:02}", finger.name()), side),
            Self::Thigh(side) => sided("thigh", side),
            Self::ThighTwist(side, n) => sided(&format!("thigh_twist_{n:02}"), side),
            Self::Calf(side) => sided("calf", side),
            Self::CalfTwist(side, n) => sided(&format!("calf_twist_{n:02}"), side),
            Self::Foot(side) => sided("foot", side),
            Self::Ball(side) => sided("ball", side),
            Self::Toe(side, toe, n) => sided(&format!("{}_{n:02}", toe.name()), side),
            Self::Socket(socket) => match socket {
                Socket::Crown => "socket_head".to_owned(),
                Socket::Back => "socket_back".to_owned(),
                Socket::Chest => "socket_chest".to_owned(),
                Socket::Belt => "socket_belt".to_owned(),
                Socket::Palm(side) => sided("socket_hand", side),
                Socket::Thigh(side) => sided("socket_thigh", side),
                Socket::Pack => "BB102_Socket".to_owned(),
            },
        }
    }

    /// The bone this one hangs from; `None` for the root.
    #[cfg_attr(not(test), expect(dead_code, reason = "read by the skeleton view"))]
    pub fn parent(self) -> Option<Self> {
        Some(match self {
            Self::Pelvis => return None,
            Self::Spine(1) => Self::Pelvis,
            Self::Spine(n) => Self::Spine(n - 1),
            Self::Neck(1) => Self::Spine(SPINE_JOINTS),
            Self::Neck(n) => Self::Neck(n - 1),
            Self::Head => Self::Neck(NECK_JOINTS),
            Self::Eye(_) => Self::Head,
            Self::Clavicle(_) => Self::Spine(SPINE_JOINTS),
            Self::UpperArm(side) => Self::Clavicle(side),
            Self::UpperArmTwist(side, _) => Self::UpperArm(side),
            Self::LowerArm(side) => Self::UpperArm(side),
            Self::LowerArmTwist(side, _) => Self::LowerArm(side),
            Self::Hand(side) => Self::LowerArm(side),
            Self::Finger(side, Finger::Thumb, 1) | Self::Finger(side, _, 0) => Self::Hand(side),
            Self::Finger(side, finger, n) => Self::Finger(side, finger, n - 1),
            Self::Thigh(_) => Self::Pelvis,
            Self::ThighTwist(side, _) => Self::Thigh(side),
            Self::Calf(side) => Self::Thigh(side),
            Self::CalfTwist(side, _) => Self::Calf(side),
            Self::Foot(side) => Self::Calf(side),
            Self::Ball(side) => Self::Foot(side),
            Self::Toe(side, _, 1) => Self::Ball(side),
            Self::Toe(side, toe, n) => Self::Toe(side, toe, n - 1),
            Self::Socket(socket) => match socket {
                Socket::Crown => Self::Head,
                Socket::Back | Socket::Chest => Self::Spine(4),
                Socket::Belt => Self::Pelvis,
                Socket::Palm(side) => Self::Hand(side),
                Socket::Thigh(side) => Self::Thigh(side),
                Socket::Pack => Self::Spine(3),
            },
        })
    }

    /// Every joint of the skeleton, then every socket.
    pub fn all() -> Vec<Self> {
        let mut bones = vec![Self::Pelvis, Self::Head];
        bones.extend((1..=SPINE_JOINTS).map(Self::Spine));
        bones.extend((1..=NECK_JOINTS).map(Self::Neck));
        for side in Side::BOTH {
            bones.extend([
                Self::Eye(side),
                Self::Clavicle(side),
                Self::UpperArm(side),
                Self::LowerArm(side),
                Self::Hand(side),
                Self::Thigh(side),
                Self::Calf(side),
                Self::Foot(side),
                Self::Ball(side),
            ]);
            for n in 1..=TWIST_JOINTS {
                bones.extend([
                    Self::UpperArmTwist(side, n),
                    Self::LowerArmTwist(side, n),
                    Self::ThighTwist(side, n),
                    Self::CalfTwist(side, n),
                ]);
            }
            for finger in Finger::ALL {
                let first = if finger == Finger::Thumb { 1 } else { 0 };
                bones.extend((first..=3).map(|n| Self::Finger(side, finger, n)));
            }
            for toe in Toe::ALL {
                bones.extend((1..=2).map(|n| Self::Toe(side, toe, n)));
            }
        }
        bones.extend(
            [
                Socket::Crown,
                Socket::Back,
                Socket::Chest,
                Socket::Belt,
                Socket::Pack,
            ]
            .map(Self::Socket),
        );
        for side in Side::BOTH {
            bones.extend([Socket::Palm(side), Socket::Thigh(side)].map(Self::Socket));
        }
        bones
    }

    #[cfg_attr(not(test), expect(dead_code, reason = "read by the skeleton view"))]
    pub fn is_socket(self) -> bool {
        matches!(self, Self::Socket(_))
    }
}

/// The entities of a character's joints and sockets.
#[derive(Component, Clone, Debug, Default)]
pub struct CharacterSkeleton {
    bones: HashMap<Bone, Entity>,
}

impl CharacterSkeleton {
    #[expect(dead_code, reason = "read by the player's body")]
    pub fn get(&self, bone: Bone) -> Option<Entity> {
        self.bones.get(&bone).copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = (Bone, Entity)> + '_ {
        self.bones.iter().map(|(&bone, &entity)| (bone, entity))
    }
}

pub(super) fn build(app: &mut App) {
    app.add_observer(map_skeleton);
    pose::build(app);
}

/// Finds every bone of a character that has just been put together, and
/// measures the body.
fn map_skeleton(
    ready: On<CharacterReady>,
    mut commands: Commands,
    assembled: Query<&Assembled>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    names: Query<&Name>,
    transforms: Query<&Transform>,
) {
    let Ok(assembled) = assembled.get(ready.entity) else {
        return;
    };
    let by_name: HashMap<&str, Entity> = children
        .iter_descendants(assembled.skeleton)
        .filter_map(|entity| Some((names.get(entity).ok()?.as_str(), entity)))
        .collect();
    let mut skeleton = CharacterSkeleton::default();
    let mut missing = Vec::new();
    for bone in Bone::all() {
        match by_name.get(bone.name().as_str()) {
            Some(&entity) => {
                skeleton.bones.insert(bone, entity);
            }
            None => missing.push(bone.name()),
        }
    }
    if !missing.is_empty() {
        error!("character: the skeleton lacks {}", missing.join(", "));
    }

    // Where each bone rests, in the character's own space: its transforms
    // up to the character, before anything has posed it.
    let rest = RestPose::new(skeleton.iter().map(|(bone, entity)| {
        let mut place = Affine3A::IDENTITY;
        let mut at = entity;
        while at != ready.entity {
            if let Ok(transform) = transforms.get(at) {
                place = transform.compute_affine() * place;
            }
            let Ok(parent) = parents.get(at) else {
                break;
            };
            at = parent.parent();
        }
        (bone, Vec3::from(place.translation))
    }));
    let mut character = commands.entity(ready.entity);
    match BodyMeasurements::from_rest(&rest) {
        Some(measurements) => {
            character.insert((skeleton, measurements));
        }
        None => {
            character.insert(skeleton);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// The contract has 101 joints and nine sockets, each named once, and
    /// every bone's parent is a bone of the skeleton.
    #[test]
    fn bones_match_the_contract() {
        let bones = Bone::all();
        let names: HashSet<String> = bones.iter().map(|bone| bone.name()).collect();
        assert_eq!(names.len(), bones.len());
        assert_eq!(bones.iter().filter(|bone| !bone.is_socket()).count(), 101);
        assert_eq!(bones.iter().filter(|bone| bone.is_socket()).count(), 9);
        for bone in &bones {
            if let Some(parent) = bone.parent() {
                assert!(bones.contains(&parent), "{bone:?} hangs from {parent:?}");
            }
        }
        assert_eq!(Bone::ROOT.parent(), None);
        assert_eq!(
            Bone::Finger(Side::Left, Finger::Index, 0).name(),
            "index_metacarpal_l"
        );
        assert_eq!(Bone::Toe(Side::Right, Toe::Big, 2).name(), "bigtoe_02_r");
        assert_eq!(
            Bone::UpperArmTwist(Side::Left, 1).name(),
            "upperarm_twist_01_l"
        );
    }
}
