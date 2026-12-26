/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where a part's nodes are for the values of its states, and on the way
//! from one value to another.

use bevy::prelude::*;

use crate::inventory::defs::{ItemDef, Motion, Rig, StateDef};

/// One state of a part model on its way to a value, or at it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moving {
    /// The value it is at, or going to.
    pub to: u8,
    pub active: bool,
    /// Seconds since it set off.
    seconds: f32,
    /// Where a slide or a turn set off from: a share of its travel, or
    /// degrees.
    start: f32,
}

/// The clip that takes a state to a value and the seconds it waits first.
fn clip_to(state: &StateDef, value: u8) -> Option<(&str, f32)> {
    match &state.motion {
        Motion::Clips {
            to_moved,
            to_rest,
            delay,
            ..
        } => Some(if value == 0 {
            (to_rest, delay.1)
        } else {
            (to_moved, delay.0)
        }),
        _ => None,
    }
}

/// The clip of the part it is fitted to that goes with a state's move to
/// a value.
pub fn partner(state: &StateDef, value: u8) -> Option<&str> {
    match &state.motion {
        Motion::Clips {
            with: Some((moved, rest)),
            ..
        } => Some(if value == 0 { rest } else { moved }),
        _ => None,
    }
}

/// Where a slide or a turn is at a value: a share of its travel, or
/// degrees.
fn target(state: &StateDef, value: u8) -> f32 {
    match &state.motion {
        Motion::Turn { degrees, .. } => degrees.get(usize::from(value)).copied().unwrap_or(0.0),
        _ => f32::from(value.min(1)),
    }
}

/// Seconds a slide or a turn takes.
fn seconds_of(state: &StateDef) -> f32 {
    match &state.motion {
        Motion::Slide { seconds, .. } | Motion::Turn { seconds, .. } => *seconds,
        Motion::Clips { .. } => 0.0,
    }
}

fn ease(share: f32) -> f32 {
    let share = share.clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

impl Moving {
    /// Still, at a value.
    pub fn at(value: u8) -> Self {
        Self {
            to: value,
            active: false,
            seconds: 0.0,
            start: 0.0,
        }
    }

    /// How far through its clip it is, 0 to 1; 1 when it is still.
    fn through(&self, rig: Option<&Rig>, state: &StateDef) -> f32 {
        if !self.active {
            return 1.0;
        }
        let Some((clip, delay)) = clip_to(state, self.to) else {
            return 1.0;
        };
        match rig.and_then(|rig| rig.clip(clip)) {
            Some(clip) if clip.duration > 0.0 => {
                ((self.seconds - delay) / clip.duration).clamp(0.0, 1.0)
            }
            _ => 1.0,
        }
    }

    /// Where a slide or a turn is now.
    fn scalar(&self, state: &StateDef) -> f32 {
        let end = target(state, self.to);
        if !self.active {
            return end;
        }
        let share = ease(self.seconds / seconds_of(state).max(1e-4));
        self.start + (end - self.start) * share
    }

    /// Sets it off to a value from wherever it is. A clip turned back
    /// midway starts the opposite clip as far from its end as this one
    /// was from its start.
    pub fn turn_to(&mut self, rig: Option<&Rig>, state: &StateDef, value: u8) {
        let through = self.through(rig, state);
        let start = self.scalar(state);
        self.to = value;
        self.start = start;
        self.active = true;
        self.seconds = match clip_to(state, value) {
            Some((clip, delay)) => match rig.and_then(|rig| rig.clip(clip)) {
                Some(clip) if through < 1.0 => delay + (1.0 - through) * clip.duration,
                Some(_) => 0.0,
                None => {
                    self.active = false;
                    0.0
                }
            },
            None => 0.0,
        };
    }

    pub fn advance(&mut self, rig: &Rig, state: &StateDef, step: f32) {
        if !self.active {
            return;
        }
        self.seconds += step;
        let ends = match clip_to(state, self.to) {
            Some((clip, delay)) => delay + rig.clip(clip).map_or(0.0, |clip| clip.duration),
            None => seconds_of(state),
        };
        if self.seconds >= ends {
            self.active = false;
        }
    }

    /// Puts the nodes of a slide at least `share` of the way out, over
    /// where the state has them: a stroke out and back that changes no
    /// value (the bolt of a shot).
    pub fn apply_stroke(&self, rig: &Rig, state: &StateDef, share: f32, pose: &mut [Transform]) {
        if let Motion::Slide { nodes, travel, .. } = &state.motion {
            let by = Vec3::from(*travel) * self.scalar(state).max(share);
            for node in nodes.iter().filter_map(|name| rig.node(name)) {
                pose[node].translation = rig.nodes[node].rest.translation + by;
            }
        }
    }

    /// Puts the nodes the state moves where it has them now.
    pub fn apply(&self, rig: &Rig, state: &StateDef, pose: &mut [Transform]) {
        match &state.motion {
            Motion::Clips { .. } => {
                let Some((clip, delay)) = clip_to(state, self.to) else {
                    return;
                };
                let Some(clip) = rig.clip(clip) else {
                    return;
                };
                let seconds = if self.active {
                    (self.seconds - delay).max(0.0)
                } else {
                    clip.duration
                };
                clip.apply(seconds, pose);
            }
            Motion::Slide { nodes, travel, .. } => {
                let by = Vec3::from(*travel) * self.scalar(state);
                for node in nodes.iter().filter_map(|name| rig.node(name)) {
                    pose[node].translation = rig.nodes[node].rest.translation + by;
                }
            }
            Motion::Turn { node, axis, .. } => {
                let (Some(node), Some(axis)) = (rig.node(node), Vec3::from(*axis).try_normalize())
                else {
                    return;
                };
                let by = Quat::from_axis_angle(axis, self.scalar(state).to_radians());
                pose[node].rotation = rig.nodes[node].rest.rotation * by;
            }
        }
    }
}

/// Where a part's nodes are with its states at these values and nothing
/// moving.
pub fn settled(rig: &Rig, def: &ItemDef, states: &[u8]) -> Vec<Transform> {
    let mut pose = rig.rest();
    for (state, value) in def.states().iter().zip(states) {
        Moving::at(*value).apply(rig, state, &mut pose);
    }
    pose
}
