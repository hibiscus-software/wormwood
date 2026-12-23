/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The player and the things around it: what it can reach, what it is
//! looking at, and the interact key, which picks that up.
//!
//! The key does nothing by itself: it asks the inventory for the same
//! action the Gear screen's menu would (`Take`, or `Equip` for a pack), and
//! the inventory checks reach and space again when the hand is on the
//! item. With no room, the prompt says so and the item stays.

use avian3d::prelude::*;
use bevy::prelude::*;
use serde::Deserialize;

use crate::{
    core::tiered_textures::on_disk,
    input::{Actions, PointerFree},
    inventory::{
        Definitions, Items,
        actions::{ActionId, actions, commit},
        instance::{Holder, ItemId},
        placement::Reject,
        storage::{Ground, View},
        world::{HolderPose, Rules, WorldItem},
    },
    physics::GameLayer,
};

use super::{Eye, Player, PlayerLook};

/// The data file, under `assets/`.
const TUNING_FILE: &str = "data/interact.ron";

/// The player is the first holder.
pub const PLAYER_HOLDER: Holder = Holder(0);

/// The numbers of the interact key (`assets/data/interact.ron`).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InteractTuning {
    pub aim_slack: f32,
    pub refusal_seconds: f32,
    pub pick_up: PickUpTuning,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickUpTuning {
    pub seconds: f32,
    pub contact: f32,
}

impl InteractTuning {
    pub fn load() -> Self {
        let path = on_disk(TUNING_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        assert!(
            tuning.pick_up.seconds > 0.0 && (0.0..=1.0).contains(&tuning.pick_up.contact),
            "{TUNING_FILE}: picking up takes time, and contact is a share of it"
        );
        tuning
    }
}

#[cfg(test)]
impl InteractTuning {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(
            include_str!("../../../assets/data/interact.ron"),
            TUNING_FILE,
        )
    }
}

/// Why the last press did nothing, shown in the prompt for a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Refusal {
    pub text: &'static str,
    /// When it stops being shown, on the game's clock.
    pub until: f32,
}

/// Something being picked up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickUp {
    pub item: ItemId,
    /// What the hand does when it is there.
    action: ActionId,
    /// Where the item lay when the hand set off.
    pub at: Vec3,
    /// When it began, on the game's clock.
    pub started: f32,
    /// How long it lasts.
    pub seconds: f32,
    /// Whether the hand has been on the item yet.
    pub taken: bool,
}

/// What the player is looking at within reach and what the interact key
/// is doing about it.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct Interact {
    pub target: Option<ItemId>,
    pub refused: Option<Refusal>,
    pub pick_up: Option<PickUp>,
}

/// The interact key was pressed on a pack while one is worn: the Gear
/// screen is to open, where the two can be swapped.
#[derive(Message, Clone, Copy, Debug)]
pub struct OpenGear;

/// What makes the player someone who carries things.
pub fn holder() -> impl Bundle {
    (
        PLAYER_HOLDER,
        Ground::default(),
        HolderPose::default(),
        Interact::default(),
    )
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

/// The item nearest the line of sight among `lying` (each an id and its
/// place), no farther along it than `limit` and no farther from it than
/// `slack`.
fn nearest_to_ray(
    origin: Vec3,
    direction: Vec3,
    limit: f32,
    slack: f32,
    lying: impl Iterator<Item = (ItemId, Vec3)>,
) -> Option<ItemId> {
    lying
        .filter_map(|(id, at)| {
            let along = (at - origin).dot(direction);
            let off = (at - origin - direction * along).length();
            (along > 0.0 && along <= limit && off <= slack).then_some((off, id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

/// Finds what the player is looking at: the item the line of sight hits,
/// or failing that the one it passes closest to, among those in reach and
/// not behind anything.
pub(super) fn look_for(
    spatial: SpatialQuery,
    rules: Res<Rules>,
    tuning: Res<InteractTuning>,
    look: Res<PlayerLook>,
    pointer: Res<PointerFree>,
    lying: Query<(&WorldItem, &Transform)>,
    player: Single<(Entity, &HolderPose, &Ground, &mut Interact), With<Player>>,
) {
    let (entity, pose, ground, mut interact) = player.into_inner();
    let direction = look.rotation() * Vec3::NEG_Z;
    let mut target = None;
    if !pointer.0 && ground.len() > 0 {
        let filter = SpatialQueryFilter::from_mask(GameLayer::interact_query_mask())
            .with_excluded_entities([entity]);
        let hit = Dir3::new(direction)
            .ok()
            .and_then(|dir| spatial.cast_ray(pose.eye, dir, rules.reach, true, &filter));
        target = hit
            .and_then(|hit| lying.get(hit.entity).ok())
            .map(|(item, _)| item.0)
            .or_else(|| {
                let limit = hit.map_or(rules.reach, |hit| hit.distance + tuning.aim_slack);
                nearest_to_ray(
                    pose.eye,
                    direction,
                    limit,
                    tuning.aim_slack,
                    lying.iter().map(|(item, at)| (item.0, at.translation)),
                )
            })
            .filter(|id| ground.contains(*id));
    }
    if interact.target != target {
        interact.target = target;
    }
}

/// The interact key: starts picking up what is looked at, or says why not.
#[allow(clippy::too_many_arguments)]
pub(super) fn press(
    actions_now: Res<Actions>,
    time: Res<Time>,
    tuning: Res<InteractTuning>,
    items: Res<Items>,
    defs: Res<Definitions>,
    lying: Query<(&WorldItem, &Transform)>,
    mut open: MessageWriter<OpenGear>,
    player: Single<(&Holder, &Ground, &mut Interact), With<Player>>,
) {
    let (holder, ground, mut interact) = player.into_inner();
    let now = time.elapsed_secs();
    if interact.refused.is_some_and(|refusal| now >= refusal.until) {
        interact.refused = None;
    }
    if !actions_now.interact || interact.pick_up.is_some() {
        return;
    }
    let Some(id) = interact.target else {
        return;
    };
    let view = View {
        items: &items,
        defs: &defs,
        ground,
        holder: *holder,
    };
    let action = if view.is_pack(id) {
        if view.worn().is_some() {
            open.write(OpenGear);
            return;
        }
        ActionId::Equip
    } else {
        ActionId::Take
    };
    let offered = actions(&view, id).into_iter().find(|a| a.id == action);
    match offered {
        Some(offered) if offered.blocked.is_none() => {
            let at = lying
                .iter()
                .find(|(item, _)| item.0 == id)
                .map_or(Vec3::ZERO, |(_, at)| at.translation);
            interact.pick_up = Some(PickUp {
                item: id,
                action,
                at,
                started: now,
                seconds: tuning.pick_up.seconds,
                taken: false,
            });
            interact.refused = None;
        }
        offered => {
            let text = offered
                .and_then(|offered| offered.blocked)
                .unwrap_or(Reject::OutOfReach.text());
            interact.refused = Some(Refusal {
                text,
                until: now + tuning.refusal_seconds,
            });
        }
    }
}

/// Carries a pick-up through: the item enters the inventory when the hand
/// is on it, not when the key is pressed.
pub(super) fn pick_up(
    time: Res<Time>,
    tuning: Res<InteractTuning>,
    mut items: ResMut<Items>,
    defs: Res<Definitions>,
    player: Single<(&Holder, &mut Ground, &mut Interact), With<Player>>,
) {
    let (holder, mut ground, mut interact) = player.into_inner();
    let Some(mut pick_up) = interact.pick_up else {
        return;
    };
    let now = time.elapsed_secs();
    let since = now - pick_up.started;
    if !pick_up.taken && since >= pick_up.seconds * tuning.pick_up.contact {
        pick_up.taken = true;
        let done = commit(
            &mut items,
            &defs,
            &mut ground,
            *holder,
            pick_up.item,
            pick_up.action,
        );
        if let Err(reject) = done {
            interact.refused = Some(Refusal {
                text: reject.text(),
                until: now + tuning.refusal_seconds,
            });
        }
    }
    interact.pick_up = (since < pick_up.seconds).then_some(pick_up);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_finds_the_nearest_to_its_line() {
        let origin = Vec3::new(0.0, 1.7, 0.0);
        let direction = Vec3::new(0.0, -0.6, -0.8);
        let on_line = origin + direction * 1.5;
        let lying = [
            (ItemId(1), on_line + Vec3::X * 0.08),
            (ItemId(2), on_line + Vec3::X * 0.03),
            (ItemId(3), on_line + Vec3::X * 0.5),
            (ItemId(4), origin - direction),
        ];
        let find =
            |limit, slack| nearest_to_ray(origin, direction, limit, slack, lying.into_iter());
        assert_eq!(find(2.0, 0.1), Some(ItemId(2)));
        assert_eq!(find(1.0, 0.1), None, "nothing behind what stops the look");
        assert_eq!(find(2.0, 0.01), None);
    }
}
