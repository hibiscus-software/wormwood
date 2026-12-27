/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The second source of targets: the parts of vehicles. What the look
//! rests on and what is offered there is the vehicle's own business
//! (`vehicle::access::target`); here the look is cast, handed over in
//! the vehicle's frame, and what comes back is made into offers.

use std::sync::Arc;

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{Act, Candidates, InteractTuning, Offer, OpenGear, Subject, Target, work};
use crate::{
    input::PointerFree,
    inventory::{
        Definitions as ItemDefs, Items,
        actions::hand_over,
        instance::Holder,
        placement::Reject,
        storage::Ground,
        world::{HolderPose, Rules, WorldItem},
    },
    physics::GameLayer,
    player::{CameraMode, Player, PlayerLook, seat, seat::Seated},
    vehicle::{
        Definitions, EngineState, Occupants, Panels, Parts, Vehicle, VehicleControls, VehiclePose,
        access::{Deed, Found, Look, offered, resolve},
        body::{VehicleBody, VehicleCollider},
        cargo::{self, Hold},
        controls::operate_in_world,
        definition::access::TargetRig,
        parts::{
            Handy, Job, ToolsWaived,
            work::{in_vehicle, lying_near},
        },
    },
};

/// Vehicles farther off than this are not asked, metres from the eye to
/// the vehicle's origin.
const NEAR: f32 = 8.0;
/// Tools lying this near count as to hand for what is offered, metres.
/// Each vehicle's own `tool_reach` decides when the work is done.
const TOOLS_NEAR: f32 = 2.0;

/// Opens or closes a panel, gets into a seat, or works a control.
struct PartAct {
    vehicle: Entity,
    deed: Deed,
}

impl Act for PartAct {
    fn run(&self, world: &mut World, who: Entity) -> Result<(), String> {
        match self.deed {
            Deed::Toggle(panel) => {
                let def = world.get::<Vehicle>(self.vehicle).ok_or(String::new())?.def;
                world.resource_scope(|world, defs: Mut<Definitions>| {
                    let occupants = world
                        .get::<Occupants>(self.vehicle)
                        .cloned()
                        .ok_or(String::new())?;
                    let mut panels = world.get_mut::<Panels>(self.vehicle).ok_or(String::new())?;
                    panels
                        .toggle_with(defs.get(def), panel, &occupants)
                        .map_err(str::to_owned)
                })
            }
            Deed::Sit(to) => seat::board(world, who, self.vehicle, to),
            Deed::Use(what) => operate_in_world(world, self.vehicle, what),
            Deed::Work(job) => work::begin(world, who, self.vehicle, job),
            Deed::Cargo => {
                let holder = *world.get::<Holder>(who).ok_or(String::new())?;
                if !world
                    .resource_mut::<Items>()
                    .open_store(holder, cargo::store_of(self.vehicle))
                {
                    return Err(String::new());
                }
                world.write_message(OpenGear);
                Ok(())
            }
            Deed::Load | Deed::Stow(_) | Deed::Unstow(_) => self.carry(world, who),
        }
    }
}

impl PartAct {
    /// Puts what is carried into the vehicle, or takes a tool out of
    /// its place: without the screen.
    fn carry(&self, world: &mut World, who: Entity) -> Result<(), String> {
        let none = String::new;
        let holder = *world.get::<Holder>(who).ok_or_else(none)?;
        let ground = world.get::<Ground>(who).ok_or_else(none)?.clone();
        let def = world.get::<Vehicle>(self.vehicle).ok_or_else(none)?.def;
        let store = cargo::store_of(self.vehicle);
        world.resource_scope(|world, mut items: Mut<Items>| {
            let defs = world.resource::<Definitions>();
            let item_defs = world.resource::<ItemDefs>();
            let data = defs.get(def).cargo.as_ref().ok_or_else(none)?;
            let said = |why: Reject| why.text().to_owned();
            match self.deed {
                Deed::Load => {
                    let id = items.in_hands(holder).ok_or_else(none)?;
                    items
                        .stow(item_defs, id, store, &data.open_compartments())
                        .map(|_| ())
                        .map_err(said)
                }
                Deed::Stow(place) => {
                    let id =
                        cargo::tool_for(&items, item_defs, holder, data, place).ok_or_else(none)?;
                    items
                        .stow(item_defs, id, store, &[data.stow_compartment(place)])
                        .map(|_| ())
                        .map_err(said)
                }
                Deed::Unstow(place) => {
                    let id = cargo::stowed_in(&items, store, data, place).ok_or_else(none)?;
                    hand_over(&mut items, item_defs, &ground, holder, id)
                        .map(|_| ())
                        .ok_or_else(none)
                }
                _ => Err(none()),
            }
        })
    }
}

/// Who looks: where from, and what they have to hand.
type Looker<'a> = (
    Entity,
    &'a Holder,
    &'a Transform,
    &'a HolderPose,
    &'a mut Candidates,
    Option<&'a Seated>,
);

type Looked<'a> = (
    Entity,
    &'a Vehicle,
    &'a Transform,
    &'a VehiclePose,
    &'a Panels,
    &'a Occupants,
    &'a VehicleBody,
    Option<(&'a VehicleControls, &'a EngineState)>,
    Option<&'a Parts>,
    Option<&'a LinearVelocity>,
);

/// Looks at the vehicles near by. On foot the look's first hit names the
/// shape; from a seat the shapes that are targets are each tried alone,
/// as the hulls of the body wrap the cab and would hide them all.
#[allow(clippy::too_many_arguments)]
pub(in crate::player) fn look_at(
    spatial: SpatialQuery,
    (rules, tuning): (Res<Rules>, Res<InteractTuning>),
    (look, mode, pointer): (Res<PlayerLook>, Res<CameraMode>, Res<PointerFree>),
    defs: Res<Definitions>,
    (items, item_defs, waived): (Res<Items>, Res<ItemDefs>, Res<ToolsWaived>),
    lying: Query<(&WorldItem, &Transform)>,
    vehicles: Query<Looked>,
    hulls: Query<(&VehicleCollider, &ChildOf)>,
    shapes: Query<(&Collider, &Transform), With<VehicleCollider>>,
    player: Single<Looker, With<Player>>,
) {
    let (who, holder, transform, pose, mut candidates, seated) = player.into_inner();
    // From a seat the look is the body's own eyes or nothing.
    if pointer.0 || (seated.is_some() && *mode != CameraMode::FirstPerson) {
        return;
    }
    let direction = look.rotation() * Vec3::NEG_Z;
    let Ok(dir) = Dir3::new(direction) else {
        return;
    };
    let reach = rules.reach + pose.eye.distance(pose.chest);
    let hit = if seated.is_some() {
        None
    } else {
        let filter = SpatialQueryFilter::from_mask(GameLayer::interact_query_mask())
            .with_excluded_entities([who]);
        spatial.cast_ray(pose.eye, dir, reach, true, &filter)
    };
    let struck = hit.and_then(|hit| {
        let (hull, parent) = hulls.get(hit.entity).ok()?;
        Some((parent.parent(), hull.0, hit.distance))
    });
    let near = lying_near(lying.iter(), transform.translation, TOOLS_NEAR);
    let hand = Handy {
        items: &items,
        defs: &item_defs,
        holder: *holder,
        near: &near,
        waived: waived.0,
    };
    for (entity, vehicle, place, pose_of, panels, occupants, body, controls, parts, velocity) in
        &vehicles
    {
        let seat = seated
            .filter(|seated| seated.vehicle == entity)
            .map(|seated| seated.seat);
        if seated.is_some() != seat.is_some()
            || place.translation.distance_squared(pose.eye) > NEAR * NEAR
        {
            continue;
        }
        let def = defs.get(vehicle.def);
        if def.interactions.is_empty() {
            continue;
        }
        let shape = match seat {
            None => struck
                .filter(|(parent, ..)| *parent == entity)
                .map(|(_, shape, distance)| (shape, distance)),
            Some(_) => def
                .access
                .interactions
                .iter()
                .filter_map(|(target, _)| match *target {
                    TargetRig::Shape(shape) => {
                        let (collider, local) = shapes.get(body.colliders[shape]).ok()?;
                        let at = *place * *local;
                        collider
                            .cast_ray(
                                at.translation,
                                at.rotation,
                                pose.eye,
                                direction,
                                reach,
                                true,
                            )
                            .map(|(distance, _)| (shape, distance))
                    }
                    TargetRig::Sphere(..) => None,
                })
                .min_by(|a, b| a.1.total_cmp(&b.1)),
        };
        let into = place.compute_affine().inverse();
        let look = Look {
            origin: into.transform_point3(pose.eye),
            direction: into.transform_vector3(direction).normalize_or_zero(),
            reach,
            slack: tuning.aim_slack,
            shape,
            blocked_at: hit.map_or(f32::INFINITY, |hit| hit.distance),
            seat,
        };
        // The tools this vehicle carries are to hand for work on it.
        let with_its_own: Vec<_> = near
            .iter()
            .copied()
            .chain(in_vehicle(&items, entity))
            .collect();
        let hand = Handy {
            near: &with_its_own,
            ..hand
        };
        let hold = Hold::of(
            def,
            &items,
            &item_defs,
            entity,
            *holder,
            look.origin,
            velocity.map_or(0.0, |velocity| velocity.0.length() * 3.6),
        );
        let found = Found {
            def,
            pose: pose_of,
            panels,
            occupants,
            controls,
            parts: parts.map(|parts| (parts, &hand)),
            cargo: hold.as_ref(),
        };
        let Some((interaction, distance)) = resolve(&found, &look) else {
            continue;
        };
        let data = &def.interactions[interaction];
        candidates.0.push(Target {
            subject: Subject::Part {
                vehicle: entity,
                interaction,
            },
            kind: data.kind.clone(),
            name: data.name.clone(),
            offers: offered(&found, interaction, seat)
                .into_iter()
                .map(|offer| Offer {
                    id: match offer.deed {
                        Deed::Toggle(_) => "toggle".to_owned(),
                        Deed::Sit(_) => "sit".to_owned(),
                        // Each of a control's lines is remembered apart.
                        Deed::Use(what) => format!("use {what:?}"),
                        // Fitting and removing are one line, as are
                        // the jack's and each thing poured.
                        Deed::Work(job) => match job {
                            Job::Fit(_) | Job::Remove(_) => "part".to_owned(),
                            Job::Jack { up, .. } => format!("jack {up}"),
                            other => format!("{other:?}"),
                        },
                        Deed::Cargo => "cargo".to_owned(),
                        Deed::Load => "load".to_owned(),
                        // Putting a tool in its place and taking it out
                        // are one line.
                        Deed::Stow(_) | Deed::Unstow(_) => "stow".to_owned(),
                    },
                    verb: offer.verb,
                    blocked: offer.blocked,
                    act: Arc::new(PartAct {
                        vehicle: entity,
                        deed: offer.deed,
                    }),
                })
                .collect(),
            distance,
        });
    }
}
