/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Carrying something in both hands (handoff V6). The inventory says
//! what is in the hands (`Location::Hands`); here it is shown in front
//! of the chest, the arms are put on it, and the body is told what it
//! cannot do meanwhile: no sprint, no jump, no lying down, and the
//! slower the heavier it is. The thing carried is only a model: it
//! collides with nothing.

use bevy::prelude::*;
use serde::Deserialize;

use super::{Eye, Player, body::PlayerBody, interact::Interact};
use crate::{
    character::animation::Hold,
    inventory::{
        Definitions, Items,
        instance::{Holder, ItemId},
        model::{Spec, assembly},
        scene::item_scene,
        world::Rules,
    },
};

/// What carrying costs (`vitals.ron`, `carry`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarryRules {
    /// Up to this weight in the hands, kg, the walk is as fast as ever;
    /// at `heavy_kg` it is `slowest` of itself, and in a straight line
    /// between.
    pub light_kg: f32,
    pub heavy_kg: f32,
    pub slowest: f32,
    /// Past `heavy_kg` the walk goes on slowing, to `crawl` of itself at
    /// `most_kg` (a truck's wheel, handoff VT1).
    pub most_kg: f32,
    pub crawl: f32,
    /// Seconds the arms take to come onto the thing and off it.
    pub arms_seconds: f32,
    /// A can that is poured from is tipped this far forward, degrees,
    /// and lifted this much, metres, over `arms_seconds`.
    pub pour_degrees: f32,
    pub pour_lift: f32,
}

impl CarryRules {
    /// The share of its walking speed a body keeps with `kg` in its
    /// hands.
    pub fn pace(&self, kg: f32) -> f32 {
        if kg > self.heavy_kg {
            let along = ((kg - self.heavy_kg) / (self.most_kg - self.heavy_kg)).min(1.0);
            return self.slowest + (self.crawl - self.slowest) * along;
        }
        let along = ((kg - self.light_kg) / (self.heavy_kg - self.light_kg)).clamp(0.0, 1.0);
        1.0 + (self.slowest - 1.0) * along
    }
}

/// What the player carries in both hands.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Carrying(pub Option<Carried>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carried {
    pub item: ItemId,
    /// With what is in it, kg.
    pub weight_kg: f32,
}

/// Something was taken up in both hands.
#[derive(Message, Clone, Copy, Debug)]
pub struct CarryStarted {
    pub item: ItemId,
}

/// What was carried was put down, stowed or fitted.
#[derive(Message, Clone, Copy, Debug)]
pub struct CarryEnded {
    pub item: ItemId,
}

/// The model of what is carried, a child of the player's body.
#[derive(Component, Clone, Debug, PartialEq)]
pub(super) struct CarriedModel {
    item: ItemId,
    scene: String,
}

/// Keeps [`Carrying`] what the inventory says is in the hands, and its
/// model with it.
pub(super) fn follow(
    mut commands: Commands,
    items: Res<Items>,
    defs: Res<Definitions>,
    mut player: Single<(&Holder, &mut Carrying), With<Player>>,
    body: Single<Entity, With<PlayerBody>>,
    models: Query<(Entity, &CarriedModel)>,
    mut told: (MessageWriter<CarryStarted>, MessageWriter<CarryEnded>),
) {
    if !items.is_changed() {
        return;
    }
    let (holder, carrying) = &mut *player;
    let held = items.in_hands(**holder).and_then(|id| items.get(id));
    let now = held.map(|item| Carried {
        item: item.id,
        weight_kg: items.loaded_weight(&defs, item.id),
    });
    let (was, is) = (
        carrying.0.map(|carried| carried.item),
        now.map(|carried| carried.item),
    );
    if carrying.0 != now {
        carrying.0 = now;
    }
    if was != is {
        if let Some(item) = was {
            told.1.write(CarryEnded { item });
        }
        if let Some(item) = is {
            told.0.write(CarryStarted { item });
        }
    }
    let wanted = held.map(|item| {
        let models = defs.get(item.def).models(item.finish, item.pose);
        CarriedModel {
            item: item.id,
            scene: models.world.clone().unwrap_or(models.inventory.clone()),
        }
    });
    let there = models.iter().next();
    if there.map(|(_, model)| model) == wanted.as_ref() {
        return;
    }
    for (old, _) in &models {
        commands.entity(old).despawn();
    }
    if let (Some(model), Some(item)) = (wanted, held) {
        // What is put together from parts is shown as it is, and kept so.
        if defs.get(item.def).assembles() {
            let spec = Spec::of(&items, &defs, item.id);
            commands.spawn((
                assembly(spec, Some(item.id), Transform::default()),
                model,
                ChildOf(*body),
            ));
        } else {
            commands.spawn((
                item_scene(&model.scene, Transform::default()),
                model,
                ChildOf(*body),
            ));
        }
    }
}

/// Holds the model in front of the chest and puts the hands on its
/// sides.
#[allow(clippy::too_many_arguments)]
pub(super) fn hold(
    time: Res<Time>,
    rules: Res<Rules>,
    vitals: Res<super::vitals::VitalsRules>,
    (items, defs): (Res<Items>, Res<Definitions>),
    player: Single<(&Eye, &Carrying, &Interact), With<Player>>,
    mut body: Single<&mut Hold, With<PlayerBody>>,
    mut models: Query<(&CarriedModel, &mut Transform)>,
    mut tipped: Local<f32>,
) {
    let (eye, carrying, interact) = *player;
    let step = time.delta_secs() / vitals.carry.arms_seconds.max(1e-3);
    // Pouring out of what is held tips it over the filler.
    let pouring = interact
        .work
        .as_ref()
        .is_some_and(|work| matches!(work.job, crate::vehicle::parts::work::Job::Pour(_)));
    *tipped = if pouring {
        (*tipped + step).min(1.0)
    } else {
        (*tipped - step).max(0.0)
    };
    let eased = *tipped * *tipped * (3.0 - 2.0 * *tipped);
    let tip = Quat::from_rotation_x((vitals.carry.pour_degrees * eased).to_radians());
    let mut next = **body;
    let held = carrying
        .0
        .and_then(|carried| items.get(carried.item))
        .and_then(|item| Some((item, defs.get(item.def).hold?)));
    match held {
        Some((item, hold)) => {
            // The body faces +Z and its left is +X; the hold is given
            // from the chest with +X to the right and -Z ahead.
            let grip = hold.transform();
            let chest = eye.point.y * rules.chest_height;
            let place = Transform {
                translation: Vec3::new(
                    -grip.translation.x,
                    chest + grip.translation.y + vitals.carry.pour_lift * eased,
                    -grip.translation.z,
                ),
                rotation: tip * grip.rotation,
                ..grip
            };
            for (model, mut at) in &mut models {
                if model.item == item.id && *at != place {
                    *at = place;
                }
            }
            let models = defs.get(item.def).models(item.finish, item.pose);
            let scene = models.world.as_ref().unwrap_or(&models.inventory);
            let bounds = if defs.get(item.def).assembles() {
                Spec::of(&items, &defs, item.id).bounds(&defs)
            } else {
                defs.bounds(scene)
            };
            let (centre, size) = bounds.map_or((Vec3::ZERO, Vec3::splat(0.3)), |bounds| {
                (bounds.centre(), bounds.size())
            });
            let side = Vec3::X * 0.5 * size.x;
            let (a, b) = (
                place.transform_point(centre + side),
                place.transform_point(centre - side),
            );
            (next.left, next.right) = if a.x >= b.x { (a, b) } else { (b, a) };
            next.amount = (next.amount + step).min(1.0);
        }
        None => next.amount = (next.amount - step).max(0.0),
    }
    if **body != next {
        **body = next;
    }
}

#[cfg(test)]
mod tests {
    use super::super::vitals::VitalsRules;

    /// A light thing costs nothing, a heavy one slows the walk to the
    /// data's share, and between it is a straight line. Heavier still (a
    /// truck's wheel, handoff VT1) it goes on down another straight line
    /// to a crawl, and no further.
    #[test]
    fn the_heavier_the_slower() {
        let rules = VitalsRules::from_repository().carry;
        assert_eq!(rules.pace(0.0), 1.0);
        assert_eq!(rules.pace(rules.light_kg), 1.0);
        assert!((rules.pace(rules.heavy_kg) - rules.slowest).abs() < 1e-6);
        assert_eq!(rules.pace(rules.most_kg), rules.crawl);
        assert_eq!(rules.pace(200.0), rules.crawl);
        let heavier = 0.5 * (rules.heavy_kg + rules.most_kg);
        assert!((rules.pace(heavier) - 0.5 * (rules.slowest + rules.crawl)).abs() < 1e-6);
        assert!((rules.pace(80.0) - 0.5333333).abs() < 1e-5 && rules.pace(150.0) == 0.3);
        let middle = 0.5 * (rules.light_kg + rules.heavy_kg);
        assert!((rules.pace(middle) - 0.5 * (1.0 + rules.slowest)).abs() < 1e-6);
        assert!((rules.pace(10.0) - 1.0).abs() < 1e-6 && (rules.pace(60.0) - 0.6).abs() < 1e-6);
    }
}
