/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How a vehicle is used by hand (handoff V4), as its data file has it:
//! the panels that open and close, the seats, what the look can rest on
//! and what the interact key then offers, and the seated cameras. Nothing
//! here names a part of a particular vehicle.

use bevy::prelude::*;
use serde::Deserialize;

use super::{VehicleDef, parts::Reservoir};

/// One part of a panel: turned from `closed` to `open`, degrees of the
/// part.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Travel {
    /// The node of one of the definition's `parts`.
    pub part: String,
    pub closed: f32,
    pub open: f32,
}

/// How a panel moves.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub enum Motion {
    /// Parts turned together (a door; a hood and its prop).
    Parts(Vec<Travel>),
    /// Clips of the full-detail model, played at the level that has them.
    Clips { open: String, close: String },
}

/// Which way a panel is going.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Open,
    Close,
}

/// What must hold of another panel before this one moves.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Need {
    pub panel: String,
    /// Fully open, or fully closed.
    pub open: bool,
    /// The way it applies to; both when left out.
    #[serde(default)]
    pub on: Option<Way>,
    /// What the prompt says when it does not hold.
    pub refusal: String,
}

/// Something that opens and closes.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PanelDef {
    pub id: String,
    pub motion: Motion,
    /// Seconds from closed to open.
    pub seconds: f32,
    /// The collision shape that goes with it: it is tried ahead of the
    /// panel, which stops and goes back before it meets anything.
    #[serde(default)]
    pub sweep: Option<String>,
    #[serde(default)]
    pub needs: Vec<Need>,
    /// Seats that must be empty before it moves either way: a cab that
    /// tilts with its seats, a bench that folds (handoff VT1).
    #[serde(default, deserialize_with = "super::present")]
    pub empty: Option<Empty>,
}

/// Seats that must be empty, and what the prompt says when one is not.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Empty {
    pub seats: Vec<String>,
    pub refusal: String,
}

/// A way into and out of a seat: the panel that must be open and where
/// one stands outside it.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Door {
    pub panel: String,
    /// The way is to a place aboard (the floor of a bed, handoff VT1):
    /// `stand` is on the vehicle's own floor, this high in its frame,
    /// not on the ground beside it. Nothing opens for it, and it is the
    /// way in for whoever stands aboard.
    #[serde(default, deserialize_with = "super::present")]
    pub floor: Option<f32>,
    /// Getting out this way opens its panel. One that does not is a way
    /// out only while the panel stands open.
    #[serde(default = "yes")]
    pub opens: bool,
    /// In the vehicle's frame, on the ground: x to its right, z back.
    pub stand: (f32, f32),
}

/// How one leg of a seat's occupant is turned from the sitting clip,
/// degrees (`character::animation::LegPose`).
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct LegDef {
    /// The knee up.
    pub lift: f32,
    /// The knee away from the other leg; negative towards it.
    pub out: f32,
    /// The knee bent further.
    pub bend: f32,
    /// The toes up.
    pub foot: f32,
}

/// How a seat's occupant sits in it: one sitting clip serves every seat,
/// and this fits it to the room this one has.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct SeatPose {
    /// Where the hips rest from the seat's socket, added to the seating's
    /// `hip_offset`: x to the seat's left, y up, z the way it faces,
    /// metres.
    pub hips: (f32, f32, f32),
    pub left: LegDef,
    pub right: LegDef,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SeatDef {
    pub id: String,
    pub name: String,
    /// The node the hips rest at.
    pub socket: String,
    /// Degrees about Y that the occupant is turned from facing ahead;
    /// positive to the left.
    #[serde(default)]
    pub facing: f32,
    /// How the occupant is fitted to it.
    #[serde(default)]
    pub pose: SeatPose,
    /// Whoever sits here has the controls.
    #[serde(default)]
    pub drives: bool,
    /// The ways in and out, in the order getting out tries them.
    pub doors: Vec<Door>,
    /// What must hold of a panel for the seat to be sat in at all: a
    /// bench folded down, a cab that is not tilted. `on` is not read.
    #[serde(default)]
    pub needs: Vec<Need>,
}

/// What the look is tested against.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub enum TargetDef {
    /// One of the definition's collision shapes: the look's first hit.
    Shape(String),
    /// A sphere about a node, which the look may miss by the aim slack;
    /// not one that is `exact` (a switch among switches).
    Sphere {
        node: String,
        radius: f32,
        #[serde(default)]
        exact: bool,
        /// Where the sphere's centre is from the node's origin, in the
        /// node's own frame: it moves with the node (a lid's middle,
        /// from its hinge).
        #[serde(default)]
        offset: (f32, f32, f32),
    },
}

/// A control of the dashboard that the interact key works (handoff V5).
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseDef {
    Ignition,
    Lights,
    Wipers,
    Hazard,
    /// The fuel selector to this tank: 0 left, 1 right.
    Tank(usize),
    Choke,
    HandThrottle,
}

/// What the interact key can do to a target.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub enum ActionDef {
    /// Opens or closes a panel; the verb for each.
    Toggle {
        panel: String,
        open: String,
        close: String,
    },
    /// Gets into a seat, or moves to it from another.
    Sit { seat: String },
    /// Works a control. The verb is the one for the state the control is
    /// in: a switch's in the order of its states, one verb for a control
    /// that is only set.
    Use { control: UseDef, verbs: Vec<String> },
    /// Fits a part to one of the fittings' slots, or takes it off
    /// (handoff V6).
    Slot { slot: String },
    /// Puts the jack under this road wheel's corner, winds it and takes
    /// it out.
    Jack { wheel: usize },
    /// Pours into a reservoir from the can in the hands, or draws out of
    /// it; with a panel named, only while that stands open.
    Fill {
        into: Reservoir,
        #[serde(default)]
        panel: Option<String>,
    },
    /// Opens the cargo on the Gear screen, or loads what is carried in
    /// both hands into it (handoff V8).
    Cargo,
    /// Puts a tool in one of the cargo's places for one, or takes it
    /// out.
    Stow { place: String },
}

/// When a target is offered at all.
#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Condition {
    /// Only to someone who is not seated in the vehicle.
    Outside,
    /// Only to someone who is.
    Inside,
    /// Only to someone in one of these seats: what is in their reach.
    Seats(Vec<String>),
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct InteractionDef {
    pub id: String,
    /// What sort of thing it is ("door", "seat"): the selector remembers
    /// the line last chosen for each kind.
    pub kind: String,
    /// What it is called in the prompt.
    pub name: String,
    pub target: TargetDef,
    pub actions: Vec<ActionDef>,
    #[serde(default)]
    pub when: Vec<Condition>,
}

/// The view out of a seated body.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FirstPerson {
    /// Degrees the view turns either way from the way the seat faces.
    pub yaw: f32,
    /// Degrees down (negative) and up.
    pub pitch: (f32, f32),
    /// The field of view, as a share of the player's setting.
    pub fov_scale: f32,
}

/// The view of the vehicle from outside.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ThirdPerson {
    /// Metres above the vehicle's origin that the camera turns about.
    pub pivot_height: f32,
    /// Metres from that point: nearest, farthest, and at the start.
    pub distance: (f32, f32),
    pub start: f32,
    /// Metres a notch of the wheel.
    pub step: f32,
    /// Degrees below (negative) and above the level.
    pub pitch: (f32, f32),
    /// The radius of the sphere cast from the pivot that keeps the camera
    /// out of the ground and walls, metres.
    pub clearance: f32,
    /// Seconds the mouse must be still before the camera turns after the
    /// vehicle, and how long it takes over most of a turn.
    pub follow_after: f32,
    pub follow_seconds: f32,
    pub fov_scale: f32,
}

/// Getting in, riding and getting out.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Seating {
    /// Seconds the body and view take from standing to the seat, from the
    /// seat to standing, and from one seat to another.
    pub enter_seconds: f32,
    pub exit_seconds: f32,
    pub move_seconds: f32,
    /// Above this speed nobody gets out, km/h.
    pub exit_below_kmh: f32,
    /// Where the hips rest from a seat's socket, in the seat's own frame
    /// (x to its left, z the way it faces), metres.
    pub hip_offset: (f32, f32, f32),
    pub first_person: FirstPerson,
    pub third_person: ThirdPerson,
}

/// A panel's parts and shape, found in the definition.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelRig {
    /// Index into the definition's `parts`, closed and open angles.
    pub parts: Vec<(usize, f32, f32)>,
    /// Indices into the definition's `clips`: open, close.
    pub clips: Option<(usize, usize)>,
    /// Index into the definition's `collision`.
    pub sweep: Option<usize>,
    /// Panel index, wanted state, the way it applies to, refusal.
    pub needs: Vec<(usize, bool, Option<Way>, String)>,
    /// The seats that must be empty, and the refusal.
    pub empty: Option<(Vec<usize>, String)>,
}

fn yes() -> bool {
    true
}

/// What kind of way a seat's door is: see [`Door`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WayKind {
    pub floor: Option<f32>,
    pub opens: bool,
}

/// A seat's node and doors, found in the definition.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SeatRig {
    /// The socket's node in the model.
    pub node: usize,
    /// Panel index and where to stand, for each door.
    pub doors: Vec<(usize, Vec2)>,
    /// What kind of way each door is.
    pub kinds: Vec<WayKind>,
    /// Panel index, wanted state and refusal, for each need.
    pub needs: Vec<(usize, bool, String)>,
}

/// A target found in the definition.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TargetRig {
    /// Index into the definition's `collision`.
    Shape(usize),
    /// A node of the model, a radius, whether the look must meet it
    /// exactly, and the centre in the node's frame.
    Sphere(usize, f32, bool, Vec3),
}

/// What an action works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionRig {
    Toggle(usize),
    Sit(usize),
    Use(UseDef),
    Slot(usize),
    Jack(usize),
    Fill(Reservoir, Option<usize>),
    Cargo,
    /// Index into the cargo's `stowage`.
    Stow(usize),
}

/// Where everything the access data names is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessRig {
    pub panels: Vec<PanelRig>,
    pub seats: Vec<SeatRig>,
    /// The target and the actions of each interaction.
    pub interactions: Vec<(TargetRig, Vec<ActionRig>)>,
}

impl VehicleDef {
    pub fn panel(&self, id: &str) -> Option<usize> {
        self.panels.iter().position(|panel| panel.id == id)
    }

    /// The seat that has the controls.
    pub fn driving_seat(&self) -> Option<usize> {
        self.seats.iter().position(|seat| seat.drives)
    }

    pub fn seat(&self, id: &str) -> Option<usize> {
        self.seats.iter().position(|seat| seat.id == id)
    }

    /// The first of `parts` on this node.
    fn part(&self, node: &str) -> Option<usize> {
        self.parts.iter().position(|part| part.node == node)
    }

    /// Finds what the access data names, or says what is missing.
    pub(super) fn access_rig(&self) -> Result<AccessRig, String> {
        let panel = |id: &str, by: &str| {
            self.panel(id)
                .ok_or_else(|| format!("{by} names panel {id}, which is not one"))
        };
        let shape = |name: &str, by: &str| {
            self.collision
                .iter()
                .position(|shape| shape == name)
                .ok_or_else(|| format!("{by} names {name}, which is not in `collision`"))
        };
        let mut rig = AccessRig::default();
        for (at, def) in self.panels.iter().enumerate() {
            let by = format!("panel {}", def.id);
            if self.panel(&def.id) != Some(at) {
                return Err(format!("{by} is defined twice"));
            }
            if def.seconds <= 0.0 {
                return Err(format!("{by} needs a time above zero"));
            }
            let mut found = PanelRig::default();
            match &def.motion {
                Motion::Parts(travels) => {
                    if travels.is_empty() {
                        return Err(format!("{by} moves no part"));
                    }
                    for travel in travels {
                        let part = self.part(&travel.part).ok_or_else(|| {
                            format!("{by} moves {}, which is not in `parts`", travel.part)
                        })?;
                        let (low, high) = self.parts[part].range;
                        if [travel.closed, travel.open]
                            .iter()
                            .any(|angle| !(low..=high).contains(angle))
                        {
                            return Err(format!("{by} takes {} out of its range", travel.part));
                        }
                        found.parts.push((part, travel.closed, travel.open));
                    }
                }
                Motion::Clips { open, close } => {
                    let clip = |name: &String| {
                        self.clips
                            .iter()
                            .position(|clip| clip == name)
                            .ok_or_else(|| format!("{by} plays {name}, which is not in `clips`"))
                    };
                    found.clips = Some((clip(open)?, clip(close)?));
                }
            }
            if let Some(name) = &def.sweep {
                found.sweep = Some(shape(name, &by)?);
            }
            for need in &def.needs {
                found.needs.push((
                    panel(&need.panel, &by)?,
                    need.open,
                    need.on,
                    need.refusal.clone(),
                ));
            }
            if let Some(empty) = &def.empty {
                let seats = empty
                    .seats
                    .iter()
                    .map(|seat| {
                        self.seat(seat)
                            .ok_or_else(|| format!("{by} names seat {seat}, which is not one"))
                    })
                    .collect::<Result<_, _>>()?;
                found.empty = Some((seats, empty.refusal.clone()));
            }
            rig.panels.push(found);
        }
        for (at, def) in self.seats.iter().enumerate() {
            let by = format!("seat {}", def.id);
            if self.seat(&def.id) != Some(at) {
                return Err(format!("{by} is defined twice"));
            }
            if !self.sockets.contains(&def.socket) {
                return Err(format!("{by}: {} is not in `sockets`", def.socket));
            }
            if def.doors.is_empty() {
                return Err(format!("{by} has no way in"));
            }
            let mut doors = Vec::new();
            for door in &def.doors {
                doors.push((panel(&door.panel, &by)?, Vec2::from(door.stand)));
            }
            let mut needs = Vec::new();
            for need in &def.needs {
                needs.push((panel(&need.panel, &by)?, need.open, need.refusal.clone()));
            }
            rig.seats.push(SeatRig {
                node: self.model.index(&def.socket).unwrap_or_default(),
                doors,
                kinds: def
                    .doors
                    .iter()
                    .map(|door| WayKind {
                        floor: door.floor,
                        opens: door.opens,
                    })
                    .collect(),
                needs,
            });
        }
        for (at, def) in self.interactions.iter().enumerate() {
            let by = format!("interaction {}", def.id);
            if self
                .interactions
                .iter()
                .position(|other| other.id == def.id)
                != Some(at)
            {
                return Err(format!("{by} is defined twice"));
            }
            if def.kind.is_empty() || def.actions.is_empty() {
                return Err(format!("{by} needs a kind and an action"));
            }
            let target = match &def.target {
                TargetDef::Shape(name) => TargetRig::Shape(shape(name, &by)?),
                TargetDef::Sphere {
                    node,
                    radius,
                    exact,
                    offset,
                } => {
                    let at = self
                        .model
                        .index(node)
                        .ok_or_else(|| format!("{by}: the model has no node {node}"))?;
                    if *radius <= 0.0 {
                        return Err(format!("{by} needs a radius above zero"));
                    }
                    TargetRig::Sphere(at, *radius, *exact, Vec3::from(*offset))
                }
            };
            let mut actions = Vec::new();
            for action in &def.actions {
                actions.push(match action {
                    ActionDef::Toggle { panel: id, .. } => ActionRig::Toggle(panel(id, &by)?),
                    ActionDef::Sit { seat } => ActionRig::Sit(
                        self.seat(seat)
                            .ok_or_else(|| format!("{by} names seat {seat}, which is not one"))?,
                    ),
                    ActionDef::Use { control, verbs } => {
                        if verbs.is_empty() {
                            return Err(format!("{by} needs a verb"));
                        }
                        ActionRig::Use(*control)
                    }
                    ActionDef::Slot { slot } => ActionRig::Slot(
                        self.fittings
                            .as_ref()
                            .and_then(|fittings| fittings.slot(slot))
                            .ok_or_else(|| format!("{by} names slot {slot}, which is not one"))?,
                    ),
                    ActionDef::Jack { wheel } => {
                        if *wheel >= self.wheels.nodes.len() || self.fittings.is_none() {
                            return Err(format!("{by}: no wheel {wheel} to jack"));
                        }
                        ActionRig::Jack(*wheel)
                    }
                    ActionDef::Fill { into, panel: open } => {
                        if self.fittings.is_none() {
                            return Err(format!("{by} fills, but there are no `fittings`"));
                        }
                        ActionRig::Fill(
                            *into,
                            match open {
                                Some(id) => Some(panel(id, &by)?),
                                None => None,
                            },
                        )
                    }
                    ActionDef::Cargo => {
                        if self.cargo.is_none() {
                            return Err(format!("{by} opens the cargo, but there is no `cargo`"));
                        }
                        ActionRig::Cargo
                    }
                    ActionDef::Stow { place } => ActionRig::Stow(
                        self.cargo
                            .as_ref()
                            .and_then(|cargo| cargo.stow(place))
                            .ok_or_else(|| {
                                format!("{by} names stowage {place}, which is not one")
                            })?,
                    ),
                });
            }
            for condition in &def.when {
                if let Condition::Seats(seats) = condition
                    && let Some(seat) = seats.iter().find(|seat| self.seat(seat).is_none())
                {
                    return Err(format!("{by} names seat {seat}, which is not one"));
                }
            }
            rig.interactions.push((target, actions));
        }
        match &self.seating {
            None if !self.seats.is_empty() => {
                return Err("seats need `seating`".to_owned());
            }
            Some(seating) => {
                let third = &seating.third_person;
                let first = &seating.first_person;
                let sound = seating.enter_seconds > 0.0
                    && seating.exit_seconds > 0.0
                    && seating.move_seconds > 0.0
                    && first.pitch.0 <= first.pitch.1
                    && first.fov_scale > 0.0
                    && third.fov_scale > 0.0
                    && third.distance.0 > 0.0
                    && third.distance.0 <= third.distance.1
                    && (third.distance.0..=third.distance.1).contains(&third.start)
                    && third.pitch.0 <= third.pitch.1
                    && third.clearance > 0.0
                    && third.follow_seconds > 0.0;
                if !sound {
                    return Err("`seating` has a time, limit or distance out of order".to_owned());
                }
            }
            None => {}
        }
        Ok(rig)
    }
}
