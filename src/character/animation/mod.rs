/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Animation: the clip set, the graph every character shares, and the
//! driver that turns a few parameters into a pose.
//!
//! A character is driven by its [`AnimationDrive`]: velocity, stance,
//! posture. Nothing here knows about input or the player; whoever moves a
//! character (the player now, other characters later) fills the drive in.
//!
//! One clip set serves every body. Clips hold rotations for every joint
//! and a translation for the pelvis alone, made for a reference body; a
//! body keeps its own joint offsets, and [`fit_pelvis`] scales the
//! pelvis's travel by its leg length after the pose is applied.
//!
//! The driver sets every clip's weight and time itself, each frame
//! (`drive`): clips are held paused and sought, never left to run, so
//! strides stay in step and nothing depends on when a clip was started.
//!
//! Update order, in `PostUpdate` (docs/decisions/0038-update-order.md):
//! [`AnimationStages::Drive`], Bevy's animation, [`AnimationStages::Fit`],
//! [`AnimationStages::Procedural`], [`AnimationStages::Ik`],
//! [`AnimationStages::Camera`], transform propagation.

pub mod blend;
pub mod clips;
mod driver;
mod hold;
mod reach;
pub mod rifle;
mod sit;

use bevy::{
    animation::{AnimatedBy, AnimationTargetId},
    app::AnimationSystems,
    gltf::Gltf,
    prelude::*,
    transform::TransformSystems,
};

pub use clips::ClipSet;
pub use driver::{AnimationDrive, AnimationReport, DrivePosture, Landing, Turning};
pub use hold::Hold;
pub use reach::Reach;
pub use sit::{LegPose, SitPose};

use super::{
    ik,
    model::Assembled,
    procedural::{self, UpperBody},
    skeleton::{BodyMeasurements, Bone, CharacterSkeleton},
};
use crate::core::loading::required;

/// Mask group of the pelvis and legs in the shared graph.
pub const LOWER_BODY_MASK_GROUP: u32 = 0;
/// Mask group of the spine, arms, neck and head in the shared graph.
pub const UPPER_BODY_MASK_GROUP: u32 = 1;

/// The stages of posing a character, in order, in `PostUpdate`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnimationStages {
    /// Weights and times of the clips are set from each drive.
    Drive,
    /// After Bevy has applied the clips: the pose is fitted to the body.
    Fit,
    /// Procedural layers: the legs fitted to a seat (`sit`), the chest of
    /// a rifle take, the lean, the spine following the view and breathing
    /// (`character::procedural`), then what the hands hold and reach for.
    Procedural,
    /// Inverse kinematics (`character::ik`): the feet on the ground, then
    /// the hands on their targets.
    Ik,
    /// The finished pose is read and the camera placed by it, before
    /// transforms are propagated: the camera is where this frame's head
    /// is.
    Camera,
}

/// What came down on the ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Contact {
    /// A foot, in an upright stride.
    #[default]
    Foot,
    /// A hand, in a crawl.
    Hand,
    /// A knee, in a crawl.
    Knee,
}

/// A foot came down, or in a crawl a hand or a knee: the pose passed one
/// of the marks of the clip it is mostly made of (`footfalls` and `crawl`
/// in the clip manifest).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Footfall {
    pub character: Entity,
    /// The left one; otherwise the right.
    pub left: bool,
    pub kind: Contact,
}

/// The graph every character plays: a node for each clip. The pose clips
/// are blended; the additive ones are laid over the blend.
#[derive(Resource, Clone, Debug)]
pub struct LocomotionGraph {
    pub graph: Handle<AnimationGraph>,
    /// The node of each clip, by [`ClipId`].
    pub nodes: Vec<AnimationNodeIndex>,
    /// The node of each rifle take, by [`rifle::TakeId`].
    pub rifle: Vec<AnimationNodeIndex>,
}

/// The clip files, held so they stay loaded: the locomotion and the
/// rifle takes.
#[derive(Resource, Clone, Debug)]
struct ClipFile {
    locomotion: Handle<Gltf>,
    rifle: Handle<Gltf>,
}

/// A character whose joints are bound to the shared graph.
#[derive(Component, Clone, Debug)]
#[require(
    AnimationDrive,
    AnimationReport,
    driver::DriverState,
    Reach,
    reach::Reached,
    Hold,
    hold::Held,
    SitPose,
    sit::Sat,
    rifle::RifleDrive,
    UpperBody
)]
pub struct AnimationRig {
    /// The entity with the [`AnimationPlayer`].
    pub player: Entity,
    pelvis: Entity,
    /// The body's leg length over the reference body's.
    pub leg_scale: f32,
    /// Where this body's pelvis rests.
    rest_pelvis: Vec3,
    /// How high this body's ankles rest.
    pub rest_ankle: f32,
    /// What [`fit_pelvis`] last wrote, to tell a pose that was applied
    /// this frame from its own work of the frame before.
    fitted: Vec3,
}

pub(super) fn build(app: &mut App) {
    rifle::build(app);
    app.insert_resource(ClipSet::load())
        .add_message::<Footfall>()
        .configure_sets(
            PostUpdate,
            (
                AnimationStages::Drive.before(AnimationSystems),
                (
                    AnimationStages::Fit,
                    AnimationStages::Procedural,
                    AnimationStages::Ik,
                    AnimationStages::Camera,
                )
                    .chain()
                    .after(AnimationSystems)
                    .before(TransformSystems::Propagate),
            ),
        )
        .add_systems(Startup, load_clips)
        .add_systems(Update, (build_graph, bind).chain())
        .add_systems(
            PostUpdate,
            (rifle::layer::play, driver::drive)
                .chain()
                .in_set(AnimationStages::Drive),
        )
        .add_systems(PostUpdate, fit_pelvis.in_set(AnimationStages::Fit))
        .add_systems(
            PostUpdate,
            (
                sit::sit,
                rifle::layer::hold_chest,
                procedural::lay,
                hold::hold,
                reach::reach,
            )
                .chain()
                .in_set(AnimationStages::Procedural),
        )
        .add_systems(
            PostUpdate,
            (
                ik::feet::plant.in_set(ik::IkSystems::Feet),
                ik::shoulder::seat_shoulders.in_set(ik::IkSystems::Shoulder),
                ik::hands::reach_hands.in_set(ik::IkSystems::Hands),
            )
                .chain()
                .in_set(AnimationStages::Ik),
        );
}

fn load_clips(
    mut commands: Commands,
    set: Res<ClipSet>,
    motion: Res<rifle::RifleMotion>,
    asset_server: Res<AssetServer>,
) {
    commands.insert_resource(ClipFile {
        locomotion: required(asset_server.load(set.file.clone())),
        rifle: required(asset_server.load(motion.file.clone())),
    });
}

/// The id a joint is animated under: its names from the pelvis down, which
/// is how the clip file's loader names its targets (the clip file's only
/// nodes are the joints, the pelvis first). The body files name theirs
/// from their own root node, which differs from body to body.
fn target_id(bone: Bone) -> AnimationTargetId {
    let mut names = vec![Name::new(bone.name())];
    let mut at = bone;
    while let Some(parent) = at.parent() {
        names.push(Name::new(parent.name()));
        at = parent;
    }
    AnimationTargetId::from_names(names.iter().rev())
}

/// True for the joints of the pelvis and legs.
pub fn of_lower_body(bone: Bone) -> bool {
    let mut at = bone;
    loop {
        match at {
            Bone::Thigh(_) | Bone::Pelvis => return true,
            Bone::Spine(_) => return false,
            _ => match at.parent() {
                Some(parent) => at = parent,
                None => return false,
            },
        }
    }
}

/// Makes the shared graph once the clip files are in.
fn build_graph(
    mut commands: Commands,
    (set, motion): (Res<ClipSet>, Res<rifle::RifleMotion>),
    file: Option<Res<ClipFile>>,
    made: Option<Res<LocomotionGraph>>,
    asset_server: Res<AssetServer>,
    files: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    let Some(file) = file.filter(|_| made.is_none()) else {
        return;
    };
    if asset_server.load_state(&file.locomotion).is_failed() {
        panic!(
            "animation: {} did not load (tools/retarget_animation makes it)",
            set.file
        );
    }
    if asset_server.load_state(&file.rifle).is_failed() {
        panic!(
            "animation: {} did not load (tools/player_motion/import_pilot.py makes it)",
            motion.file
        );
    }
    let (Some(gltf), Some(takes)) = (files.get(&file.locomotion), files.get(&file.rifle)) else {
        return;
    };
    // Every pose clip is blended under one node; the additive clip is
    // laid over the result.
    let mut graph = AnimationGraph::new();
    let layers = graph.add_additive_blend(1.0, graph.root);
    let poses = graph.add_blend(1.0, layers);
    let additive = set.name(set.land_bend);
    let nodes = set
        .clips
        .iter()
        .map(|(name, _)| {
            let clip = gltf
                .named_animations
                .get(name.as_str())
                .unwrap_or_else(|| panic!("animation: {} has no clip {name}", set.file));
            let parent = if name == additive { layers } else { poses };
            graph.add_clip(clip.clone(), 1.0, parent)
        })
        .collect();
    // The rifle takes are poses among the others. One of the upper body
    // is kept off the pelvis and legs, which go on as the locomotion has
    // them (`rifle::layer`).
    let rifle = motion
        .takes
        .iter()
        .map(|take| {
            let clip = takes
                .named_animations
                .get(take.name.as_str())
                .unwrap_or_else(|| panic!("animation: {} has no clip {}", motion.file, take.name));
            let mask = match take.layer {
                rifle::Layer::Upper => 1 << LOWER_BODY_MASK_GROUP,
                rifle::Layer::Full => 0,
            };
            graph.add_clip_with_mask(clip.clone(), mask, 1.0, poses)
        })
        .collect();
    for bone in Bone::all().into_iter().filter(|bone| !bone.is_socket()) {
        let group = if of_lower_body(bone) {
            LOWER_BODY_MASK_GROUP
        } else {
            UPPER_BODY_MASK_GROUP
        };
        graph.add_target_to_mask_group(target_id(bone), group);
    }
    commands.insert_resource(LocomotionGraph {
        graph: graphs.add(graph),
        nodes,
        rifle,
    });
}

/// A character that is whole and measured but not bound yet.
type Unbound = (With<Assembled>, Without<AnimationRig>);

/// Binds a character's joints to the shared graph.
fn bind(
    mut commands: Commands,
    graph: Option<Res<LocomotionGraph>>,
    set: Res<ClipSet>,
    characters: Query<(Entity, &Assembled, &CharacterSkeleton, &BodyMeasurements), Unbound>,
    children: Query<&Children>,
    mut players: Query<&mut AnimationPlayer>,
) {
    let Some(graph) = graph else {
        return;
    };
    for (entity, assembled, skeleton, measurements) in &characters {
        let Some(pelvis) = skeleton.get(Bone::Pelvis) else {
            continue;
        };
        // The body file's loader has put a player on its root node; a
        // body file without a clip of its own has none.
        let player = children
            .iter_descendants(assembled.skeleton)
            .find(|&entity| players.contains(entity))
            .unwrap_or(assembled.skeleton);
        commands
            .entity(player)
            .insert(AnimationGraphHandle(graph.graph.clone()));
        let mut fresh = AnimationPlayer::default();
        let playing = match players.get_mut(player) {
            Ok(playing) => playing.into_inner(),
            Err(_) => &mut fresh,
        };
        playing.stop_all();
        for &node in graph.nodes.iter().chain(&graph.rifle) {
            playing.play(node).set_weight(0.0).pause();
        }
        if !players.contains(player) {
            commands.entity(player).insert(fresh);
        }
        for (bone, joint) in skeleton.iter().filter(|(bone, _)| !bone.is_socket()) {
            commands
                .entity(joint)
                .insert((target_id(bone), AnimatedBy(player)));
        }
        commands.entity(entity).insert(AnimationRig {
            player,
            pelvis,
            leg_scale: measurements.leg_length / set.reference.leg_length,
            rest_pelvis: measurements.pelvis,
            rest_ankle: measurements.ankle_height,
            fitted: Vec3::NAN,
        });
    }
}

/// Scales the pelvis's travel about its rest place to the body's legs. The
/// clips were made for the reference body; without this a body with
/// shorter legs would hang above the ground it stands on.
fn fit_pelvis(
    set: Res<ClipSet>,
    mut rigs: Query<&mut AnimationRig>,
    mut joints: Query<&mut Transform>,
) {
    for mut rig in &mut rigs {
        let Ok(mut pelvis) = joints.get_mut(rig.pelvis) else {
            continue;
        };
        // Not posed since it was last fitted: leave it.
        if pelvis.translation == rig.fitted {
            continue;
        }
        let travel = pelvis.translation - set.reference.pelvis;
        pelvis.translation = rig.rest_pelvis + travel * rig.leg_scale;
        rig.fitted = pelvis.translation;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::skeleton::Side;

    #[test]
    fn joints_are_named_from_the_pelvis() {
        let names = [Name::new("pelvis"), Name::new("thigh_l")];
        assert_eq!(
            target_id(Bone::Thigh(Side::Left)),
            AnimationTargetId::from_names(names.iter())
        );
        assert_eq!(
            target_id(Bone::Pelvis),
            AnimationTargetId::from_names(names[..1].iter())
        );
    }

    #[test]
    fn the_body_splits_at_the_spine() {
        assert!(of_lower_body(Bone::Pelvis));
        assert!(of_lower_body(Bone::Ball(Side::Right)));
        assert!(of_lower_body(Bone::ThighTwist(Side::Left, 1)));
        assert!(!of_lower_body(Bone::Spine(1)));
        assert!(!of_lower_body(Bone::Hand(Side::Left)));
        assert!(!of_lower_body(Bone::Eye(Side::Left)));
    }
}
