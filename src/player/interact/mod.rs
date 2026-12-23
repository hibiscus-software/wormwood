/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The player and the things around it: what it can reach and where it
//! puts things down.

use bevy::prelude::*;

use crate::inventory::{
    instance::Holder,
    storage::Ground,
    world::{HolderPose, Rules},
};

use super::{Eye, Player, PlayerLook};

/// The player is the first holder.
pub const PLAYER_HOLDER: Holder = Holder(0);

/// What makes the player someone who carries things.
pub fn holder() -> impl Bundle {
    (PLAYER_HOLDER, Ground::default(), HolderPose::default())
}

/// Says where the player's eyes and chest are and which way it looks.
pub(super) fn pose(
    rules: Res<Rules>,
    look: Res<PlayerLook>,
    mut player: Single<(&Transform, &Eye, &mut HolderPose), With<Player>>,
) {
    let (transform, eye, pose) = &mut *player;
    let chest = eye.point * Vec3::new(1.0, rules.chest_height, 1.0);
    **pose = HolderPose {
        eye: transform.transform_point(eye.point),
        chest: transform.transform_point(chest),
        yaw: look.yaw,
    };
}
