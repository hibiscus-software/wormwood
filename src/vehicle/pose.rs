/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where a vehicle's moving parts are. The pose is the vehicle's own state,
//! kept whichever detail level is shown: it is written to the nodes of
//! every spawned level by name, and to the collision shapes that hang from
//! moving parts.

use bevy::prelude::*;

use super::{
    Vehicle,
    definition::{Definitions, VehicleDef},
    lod::{LevelRig, VehicleLevel},
};

/// Where a rigid axle is: risen from rest with its wheels and tilted
/// between them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxlePose {
    /// Metres up from rest.
    pub lift: f32,
    /// Radians about the vehicle's length; positive lifts the right wheel.
    pub roll: f32,
}

/// The pose of a vehicle's moving parts.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct VehiclePose {
    /// Degrees from rest, one for each of the definition's `parts`.
    pub parts: Vec<f32>,
    /// Degrees about Y at each wheel's hub, one for each of the
    /// definition's wheels; positive turns left. Wheels that do not steer
    /// stay at zero.
    pub steer: Vec<f32>,
    /// Radians rolled forward, one for each of the definition's wheels.
    pub spin: Vec<f32>,
    /// One for each of the chassis's axles.
    pub axles: Vec<AxlePose>,
    /// Metres each wheel has risen from rest: what the axles say, for the
    /// detail levels that have wheels and no axles.
    pub lift: Vec<f32>,
}

impl VehiclePose {
    pub fn rest(def: &VehicleDef) -> Self {
        Self {
            parts: vec![0.0; def.parts.len()],
            steer: vec![0.0; def.wheels.nodes.len()],
            spin: vec![0.0; def.wheels.nodes.len()],
            axles: vec![AxlePose::default(); def.rig.axles.len()],
            lift: vec![0.0; def.wheels.nodes.len()],
        }
    }

    /// Sets a part's angle, kept inside its travel.
    pub fn set_part(&mut self, def: &VehicleDef, part: usize, degrees: f32) {
        let (low, high) = def.parts[part].range;
        self.parts[part] = degrees.clamp(low, high);
    }

    fn part_turn(&self, def: &VehicleDef, part: usize) -> Quat {
        if def.parts[part].slides {
            return Quat::IDENTITY;
        }
        let axis = def.parts[part]
            .pivot
            .and_then(|pivot| Vec3::from(pivot.axis).try_normalize())
            .unwrap_or_else(|| def.parts[part].axis.vector());
        Quat::from_axis_angle(axis, self.parts[part].to_radians())
    }

    /// How far a node is moved, in its own frame, by its parts turning
    /// about a line that does not pass through its origin: what keeps
    /// the point on that line where it was.
    fn node_swing(&self, def: &VehicleDef, part: usize, turn: Quat) -> Vec3 {
        let node = def.rig.parts[part];
        def.rig
            .parts
            .iter()
            .enumerate()
            .filter(|&(_, &at)| at == node)
            .find_map(|(other, _)| def.parts[other].pivot)
            .map_or(Vec3::ZERO, |pivot| {
                let at = Vec3::from(pivot.at);
                at - turn * at
            })
    }

    /// How far the node part `part` is on has slid from rest, in its own
    /// frame, metres: the parts on it that slide, together.
    pub(super) fn node_slide(&self, def: &VehicleDef, part: usize) -> Vec3 {
        let node = def.rig.parts[part];
        def.rig
            .parts
            .iter()
            .enumerate()
            .filter(|&(other, &at)| at == node && def.parts[other].slides)
            .map(|(other, _)| def.parts[other].axis.vector() * (self.parts[other] * 1e-3))
            .sum()
    }

    /// The turn of the node part `part` is on: this part's and that of
    /// every other part on the same node (a lever that leans two ways is
    /// two parts), in the order the definition lists them.
    fn node_turn(&self, def: &VehicleDef, part: usize) -> Quat {
        let node = def.rig.parts[part];
        def.rig
            .parts
            .iter()
            .enumerate()
            .filter(|&(_, &at)| at == node)
            .fold(Quat::IDENTITY, |turn, (other, _)| {
                turn * self.part_turn(def, other)
            })
    }

    fn steer_turn(&self, def: &VehicleDef, wheel: usize) -> Quat {
        let (low, high) = def.wheels.steer_range;
        Quat::from_rotation_y(self.steer[wheel].clamp(low, high).to_radians())
    }

    /// An axle node under the pose, given its rest transform.
    fn axle_place(&self, axle: usize, rest: &Transform) -> Transform {
        let pose = self.axles[axle];
        Transform {
            translation: rest.translation + Vec3::Y * pose.lift,
            rotation: rest.rotation * Quat::from_rotation_z(pose.roll),
            scale: rest.scale,
        }
    }

    fn spin_turn(&self, def: &VehicleDef, wheel: usize) -> Quat {
        Quat::from_rotation_x(def.wheels.nodes[wheel].spin_sign * self.spin[wheel])
    }

    /// A node of the full-detail model under this pose: its transform
    /// relative to its parent, given its rest transform.
    pub fn local(&self, def: &VehicleDef, node: usize, rest: &Transform) -> Transform {
        let rig = &def.rig;
        let turn = if let Some(part) = rig.parts.iter().position(|&at| at == node) {
            let turn = self.node_turn(def, part);
            let moved = self.node_slide(def, part) + self.node_swing(def, part, turn);
            return Transform {
                translation: rest.translation + rest.rotation * moved,
                rotation: rest.rotation * turn,
                scale: rest.scale,
            };
        } else if let Some(wheel) = rig.wheels.iter().position(|&(at, _)| at == node) {
            self.spin_turn(def, wheel)
        } else if let Some(wheel) = rig
            .wheels
            .iter()
            .position(|&(_, steer)| steer == Some(node))
        {
            self.steer_turn(def, wheel)
        } else if let Some(axle) = rig.axles.iter().position(|&at| at == node) {
            return self.axle_place(axle, rest);
        } else {
            return *rest;
        };
        rest.with_rotation(rest.rotation * turn)
    }

    /// How each half of a damper is turned from its rest so that it
    /// points at the other's eye: the upper half, the lower half, each
    /// in its parent's frame.
    pub fn damper_turns(&self, def: &VehicleDef, damper: usize) -> (Quat, Quat) {
        let rig = &def.rig.dampers[damper];
        let (high, low) = (self.to_root(def, rig.upper), self.to_root(def, rig.lower));
        let along = low.translation - high.translation;
        // Each half's own turn is in what `to_root` gives back: taken
        // out, what is left is its parent's frame.
        let aim = |half: &Transform, rest: Vec3, towards: Vec3| {
            let wanted = (half.rotation.inverse() * towards).normalize_or(rest);
            Quat::from_rotation_arc(rest, wanted)
        };
        (
            aim(&high, rig.upper_rest, along),
            aim(&low, rig.lower_rest, -along),
        )
    }

    /// A node of the full-detail model in the vehicle's frame.
    pub fn to_root(&self, def: &VehicleDef, node: usize) -> Transform {
        def.model
            .to_root(node, |node, rest| self.local(def, node, rest))
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(Update, apply_pose.after(super::lod::LevelSystems));
}

/// Writes the pose to the nodes of each spawned level, when the pose has
/// changed or the level has just arrived.
fn apply_pose(
    defs: Res<Definitions>,
    vehicles: Query<(&Vehicle, Ref<VehiclePose>)>,
    levels: Query<(&ChildOf, Ref<LevelRig>), With<VehicleLevel>>,
    mut transforms: Query<&mut Transform>,
) {
    for (holder, rig) in &levels {
        let Ok((vehicle, pose)) = vehicles.get(holder.parent()) else {
            continue;
        };
        if !(pose.is_changed() || rig.is_added()) {
            continue;
        }
        let def = defs.get(vehicle.def);
        for (part, node) in rig.parts.iter().enumerate() {
            if def.parts[part].slides
                && let Some((entity, rest)) = *node
                && let Ok(mut transform) = transforms.get_mut(entity)
            {
                transform.translation = rig.parts_at[part] + rest * pose.node_slide(def, part);
            }
        }
        let mut turn = |node: Option<(Entity, Quat)>, by: Quat, before: Quat| {
            if let Some((entity, rest)) = node
                && let Ok(mut transform) = transforms.get_mut(entity)
            {
                transform.rotation = before * rest * by;
            }
        };
        for (part, node) in rig.parts.iter().enumerate() {
            turn(*node, pose.node_turn(def, part), Quat::IDENTITY);
        }
        for (wheel, nodes) in rig.wheels.iter().enumerate() {
            let steered = def.wheels.nodes[wheel].steer.is_some();
            // The coarsest level has no hubs: its steered wheels turn
            // about the vehicle's Y themselves.
            let before = if steered && nodes.steer.is_none() {
                pose.steer_turn(def, wheel)
            } else {
                Quat::IDENTITY
            };
            turn(nodes.steer, pose.steer_turn(def, wheel), Quat::IDENTITY);
            turn(nodes.wheel, pose.spin_turn(def, wheel), before);
        }
        for (axle, node) in rig.axles.iter().enumerate() {
            if let Some((entity, rest)) = node
                && let Ok(mut transform) = transforms.get_mut(*entity)
            {
                *transform = pose.axle_place(axle, rest);
            }
        }
        // The dampers' halves, each aimed at the other's eye.
        for (damper, halves) in rig.dampers.iter().enumerate() {
            let Some((upper, lower)) = halves else {
                continue;
            };
            let (high, low) = pose.damper_turns(def, damper);
            for ((entity, rest), by) in [(upper, high), (lower, low)] {
                if let Ok(mut transform) = transforms.get_mut(*entity) {
                    transform.rotation = by * *rest;
                }
            }
        }
        // A level without axles lifts each wheel by itself.
        if rig.axles.iter().all(Option::is_none) {
            for (wheel, nodes) in rig.wheels.iter().enumerate() {
                if let Some((entity, _)) = nodes.wheel
                    && let Ok(mut transform) = transforms.get_mut(entity)
                {
                    transform.translation = nodes.rest_at + Vec3::Y * pose.lift[wheel];
                }
            }
        }
    }
}
