/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a look at a vehicle rests on, and what the interact key then
//! offers. Both are worked out from the definition's `interactions` and
//! the vehicle's state alone, in the vehicle's own frame; who is looking
//! is only "someone in this seat" or "someone outside".

use bevy::prelude::*;

use super::{
    super::{
        EngineState, VehicleControls,
        cargo::{self, Hold},
        controls::{
            Operate,
            operate::{Seen, operate},
        },
        definition::{
            VehicleDef,
            access::{ActionDef, ActionRig, Condition, TargetRig, UseDef, Way},
            parts::Reservoir,
            powertrain::Gear,
        },
        parts::{
            Handy, Job, Parts,
            work::{Line, fill_offers, jack_offers, repair_offers, slot_offers},
        },
        pose::VehiclePose,
    },
    panels::Panels,
    seats::Occupants,
};

/// A vehicle as the interact key finds it.
#[derive(Clone, Copy)]
pub struct Found<'a> {
    pub def: &'a VehicleDef,
    pub pose: &'a VehiclePose,
    pub panels: &'a Panels,
    pub occupants: &'a Occupants,
    /// Where the controls are, and what the engine is doing; a vehicle
    /// that is not driven has neither.
    pub controls: Option<(&'a VehicleControls, &'a EngineState)>,
    /// What is fitted to it, and what whoever looks has to hand: both or
    /// no work on its parts is offered.
    pub parts: Option<(&'a Parts, &'a Handy<'a>)>,
    /// Its cargo as whoever looks finds it (handoff V8); without it
    /// nothing of the cargo is offered.
    pub cargo: Option<&'a Hold>,
}

/// A seat is reached from outside through a door at least this far open.
pub const WAY_IN: f32 = 0.5;
/// Someone stands aboard, in reach of a seat's place there, when their
/// eyes are this far above its floor and within this of it, metres.
const ABOARD_EYE: f32 = 0.8;
const ABOARD_REACH: f32 = 4.0;

/// Somebody is at a door when their eyes are within this of where it is
/// stood at, metres on the ground.
const AT_DOOR: f32 = 1.2;

/// Two seats whose middles are this near the same distance off a look's
/// line are both on it, metres.
const SAME_LINE: f32 = 0.03;

/// A look, in the vehicle's frame.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub origin: Vec3,
    /// Unit length.
    pub direction: Vec3,
    /// How far the looker reaches, metres.
    pub reach: f32,
    /// How far the look may miss a sphere and still find it.
    pub slack: f32,
    /// The collision shape of this vehicle the look meets first, and how
    /// far off; none when it meets something else first, or nothing.
    pub shape: Option<(usize, f32)>,
    /// How far off the look meets anything at all.
    pub blocked_at: f32,
    /// The seat the looker is in.
    pub seat: Option<usize>,
}

/// Where a ray enters a sphere, if it does ahead of its origin. Zero from
/// inside.
fn enters(origin: Vec3, direction: Vec3, centre: Vec3, radius: f32) -> Option<f32> {
    let to = centre - origin;
    let along = to.dot(direction);
    let off_squared = to.length_squared() - along * along;
    let inside = radius * radius - off_squared;
    if inside < 0.0 {
        return None;
    }
    let entry = along - inside.sqrt();
    if entry >= 0.0 {
        Some(entry)
    } else {
        (along + inside.sqrt() >= 0.0).then_some(0.0)
    }
}

/// Whether a seat can be reached at all by someone not in a seat, whose
/// eyes are at `from`: one of its doors stands open, or they stand
/// aboard where it is got into (a bed, handoff VT1).
fn way_in(def: &VehicleDef, panels: &Panels, seat: usize, from: Vec3) -> bool {
    let seat = &def.access.seats[seat];
    seat.doors
        .iter()
        .zip(&seat.kinds)
        .any(|(&(panel, stand), kind)| match kind.floor {
            Some(floor) => from.y > floor + ABOARD_EYE && from.xz().distance(stand) < ABOARD_REACH,
            None => panels.fraction(panel) >= WAY_IN,
        })
}

/// Whether eyes at `from` are where one of a seat's open doors is stood
/// at.
fn at_door(def: &VehicleDef, panels: &Panels, seat: usize, from: Vec3) -> bool {
    let seat = &def.access.seats[seat];
    seat.doors
        .iter()
        .zip(&seat.kinds)
        .any(|(&(panel, stand), kind)| {
            kind.floor.is_none()
                && panels.fraction(panel) >= WAY_IN
                && from.xz().distance(stand) < AT_DOOR
        })
}

/// The interaction a look rests on and how far off it is: the nearest of
/// those in reach and in sight that offer anything.
///
/// A shape is found when it is the first thing the look meets. A sphere
/// may be missed by the slack, and is in sight when nothing is met more
/// than the slack in front of it: so a small thing on a surface (a fuel
/// cap) is found before the surface, and a thing behind a closed panel
/// is not found at all.
pub fn resolve(vehicle: &Found, look: &Look) -> Option<(usize, f32)> {
    let Found {
        def, pose, panels, ..
    } = *vehicle;
    // What lies under a lid that stands open (the engine under the
    // hood) is reached past the body's hulls, which are coarse there
    // and do not move with the lid, and before the lid itself.
    let bared = |actions: &[ActionRig]| {
        actions
            .iter()
            .any(|action| under(def, action).is_some_and(|panel| panels.0[panel].is_open()))
    };
    // The best so far, and its rank: what is under an open lid first,
    // then what the look goes through before what it only passes within
    // the slack of (a fuel cap above a wheel does not take the look
    // that is on the wheel), then the nearest. From a seat the spheres
    // are small things close together and close to the eye (switches,
    // the seat beside): there the one nearest the line of the look is
    // the nearest, not the one nearest the eye (handoff VT1c). Two
    // seats are told apart that way from outside too: the far seat of a
    // bench is looked at past the near one.
    let mut found: Option<(usize, f32)> = None;
    let mut best = (true, true, f32::INFINITY);
    // How far the best's centre is off the line, when it is a seat.
    let mut best_seat: Option<f32> = None;
    for (at, (target, actions)) in def.access.interactions.iter().enumerate() {
        let inside = look.seat.is_none() && bared(actions);
        let mut grazed = false;
        let mut off_line = None;
        let mut seat_off = None;
        let distance = match *target {
            TargetRig::Shape(shape) => match look.shape {
                Some((hit, distance)) if hit == shape => distance,
                _ => continue,
            },
            TargetRig::Sphere(node, radius, exact, offset) => {
                let centre = pose.to_root(def, node).transform_point(offset);
                let slack = if exact { 0.0 } else { look.slack };
                let Some(distance) = enters(look.origin, look.direction, centre, radius + slack)
                else {
                    continue;
                };
                grazed = enters(look.origin, look.direction, centre, radius).is_none();
                let to = centre - look.origin;
                let along = to.dot(look.direction);
                let off = (to.length_squared() - along * along).max(0.0).sqrt();
                if look.seat.is_some() {
                    off_line = Some(off);
                } else if actions
                    .iter()
                    .any(|action| matches!(action, ActionRig::Sit(_)))
                {
                    seat_off = Some(off);
                }
                // A seat is not reached through a shut door.
                let seats = actions.iter().filter_map(|action| match action {
                    ActionRig::Sit(seat) => Some(*seat),
                    _ => None,
                });
                let is_seat = seats.clone().next().is_some();
                if look.seat.is_none()
                    && is_seat
                    && !seats
                        .clone()
                        .any(|seat| way_in(def, panels, seat, look.origin))
                {
                    continue;
                }
                // From a seat everything inside is in sight; the body's
                // hulls wrap the cab and would hide it all. They hide a
                // seat behind its open door as well, from eyes that are
                // lower than a truck's cab floor: to somebody standing
                // at a seat's open door the seat is in sight past the
                // vehicle's own shapes, though not past anything else
                // (handoff VT1c).
                let past_own = look.shape.is_some()
                    && seats
                        .clone()
                        .any(|seat| at_door(def, panels, seat, look.origin));
                if look.seat.is_none()
                    && !inside
                    && !past_own
                    && distance > look.blocked_at + look.slack
                {
                    continue;
                }
                distance
            }
        };
        let rank = (!inside, grazed, off_line.unwrap_or(distance));
        // Two seats as good as on the line are told apart by the eye.
        let worse = match (seat_off, best_seat) {
            (Some(off), Some(best_off)) if (off - best_off).abs() > SAME_LINE => {
                (rank.0, rank.1, off) >= (best.0, best.1, best_off)
            }
            _ => rank >= best,
        };
        if distance > look.reach || worse || offered(vehicle, at, look.seat).is_empty() {
            continue;
        }
        found = Some((at, distance));
        best = rank;
        best_seat = seat_off;
    }
    found
}

/// What the interact key can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    /// Open or close this panel.
    Toggle(usize),
    /// Get into this seat, or move to it.
    Sit(usize),
    /// Work one of the controls.
    Use(Operate),
    /// Work on its parts: fit, remove, jack, pour.
    Work(Job),
    /// Open its cargo on the Gear screen (handoff V8).
    Cargo,
    /// Put what is carried in both hands into its cargo.
    Load,
    /// Put a tool that is carried into this place for one, or take the
    /// tool that is there.
    Stow(usize),
    Unstow(usize),
}

/// The lid an action's thing lies under: a part's, a filler's, a stowed
/// tool's, and the tailgate the cargo is behind.
fn under(def: &VehicleDef, action: &ActionRig) -> Option<usize> {
    match *action {
        ActionRig::Slot(slot) => def.rig.fittings.slots[slot].panel,
        ActionRig::Fill(_, panel) => panel,
        ActionRig::Stow(place) => def.rig.cargo.stowage[place].1,
        // A tailgate that lies open at rest is not a lid to shut.
        ActionRig::Cargo => def
            .rig
            .cargo
            .panel
            .filter(|_| def.cargo.as_ref().is_some_and(|cargo| !cargo.lies_open)),
        _ => None,
    }
}

/// The state a control is in, as its verbs are listed, and what using it
/// does.
fn used(control: UseDef, controls: &VehicleControls) -> (usize, Operate) {
    match control {
        UseDef::Ignition => (usize::from(controls.ignition), Operate::Ignition),
        UseDef::Lights => (
            match (controls.lights, controls.high_beam) {
                (false, _) => 0,
                (true, false) => 1,
                (true, true) => 2,
            },
            Operate::Lights,
        ),
        UseDef::Wipers => (usize::from(controls.wipers), Operate::Wipers),
        UseDef::Hazard => (usize::from(controls.hazard), Operate::Hazard),
        UseDef::Tank(tank) => (0, Operate::Tank(tank)),
        UseDef::Choke => (usize::from(controls.choke > 0.0), Operate::Choke),
        UseDef::HandThrottle => (
            usize::from(controls.hand_throttle > 0.0),
            Operate::HandThrottle,
        ),
    }
}

/// One line the selector shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    pub deed: Deed,
    pub verb: String,
    /// Why it cannot be done now; it is shown and refused.
    pub blocked: Option<String>,
}

/// What an interaction offers someone in `seat` (or outside), in the
/// order of its data.
pub fn offered(vehicle: &Found, interaction: usize, seat: Option<usize>) -> Vec<Offered> {
    let Found {
        def,
        panels,
        controls,
        parts,
        cargo: hold,
        ..
    } = *vehicle;
    let work = |lines: Vec<Line>| {
        lines.into_iter().map(|(job, verb, blocked)| Offered {
            deed: Deed::Work(job),
            verb,
            blocked,
        })
    };
    let open = |panel: Option<usize>| panel.is_none_or(|panel| panels.0[panel].is_open());
    let data = &def.interactions[interaction];
    let met = data.when.iter().all(|condition| match condition {
        Condition::Outside => seat.is_none(),
        Condition::Inside => seat.is_some(),
        Condition::Seats(seats) => seat.is_some_and(|seat| seats.contains(&def.seats[seat].id)),
    });
    if !met {
        return Vec::new();
    }
    let mut lines: Vec<Offered> = data
        .actions
        .iter()
        .zip(&def.access.interactions[interaction].1)
        .flat_map(|(action, rig)| match (action, *rig) {
            (ActionDef::Slot { .. }, ActionRig::Slot(slot)) => {
                let Some((parts, hand)) = parts else {
                    return Vec::new();
                };
                if !open(def.rig.fittings.slots[slot].panel) {
                    return Vec::new();
                }
                work(slot_offers(def, parts, hand, slot)).collect()
            }
            (ActionDef::Jack { .. }, ActionRig::Jack(wheel)) => {
                let Some((parts, hand)) = parts else {
                    return Vec::new();
                };
                // It cannot roll with the handbrake on or in gear.
                let held = controls.is_none_or(|(controls, state)| {
                    controls.handbrake || state.gear != Gear::Neutral
                });
                work(jack_offers(def, parts, hand, wheel, held)).collect()
            }
            (ActionDef::Fill { .. }, ActionRig::Fill(into, panel)) => {
                let Some((parts, hand)) = parts else {
                    return Vec::new();
                };
                if !open(panel) {
                    return Vec::new();
                }
                // The engine's repair kit goes in where its oil does.
                let mut lines = fill_offers(def, parts, hand, into);
                if into == Reservoir::Oil {
                    let engine = controls.map_or((false, 0.0), |(_, state)| {
                        (state.running, state.temperature)
                    });
                    lines.extend(repair_offers(def, parts, hand, engine));
                }
                work(lines).collect()
            }
            (ActionDef::Cargo, ActionRig::Cargo) => {
                let Some(hold) = hold else {
                    return Vec::new();
                };
                let blocked = cargo::barred(def, panels, hold.eye, hold.speed_kmh);
                let mut lines = Vec::new();
                // What is carried in both hands goes in first.
                if let Some(why) = hold.carried {
                    lines.push(Offered {
                        deed: Deed::Load,
                        verb: "Load".to_owned(),
                        blocked: blocked.clone().or(why.map(str::to_owned)),
                    });
                }
                lines.push(Offered {
                    deed: Deed::Cargo,
                    verb: "Cargo".to_owned(),
                    blocked,
                });
                lines
            }
            (ActionDef::Stow { .. }, ActionRig::Stow(place)) => {
                let (Some(hold), Some(data)) = (hold, &def.cargo) else {
                    return Vec::new();
                };
                if !open(def.rig.cargo.stowage[place].1) {
                    return Vec::new();
                }
                let name = lower_first(&data.stowage[place].name);
                match hold.places.get(place) {
                    Some((true, _)) => vec![Offered {
                        deed: Deed::Unstow(place),
                        verb: format!("Take {name}"),
                        blocked: None,
                    }],
                    Some((false, true)) => vec![Offered {
                        deed: Deed::Stow(place),
                        verb: format!("Stow {name}"),
                        blocked: None,
                    }],
                    _ => Vec::new(),
                }
            }
            _ => one(action, rig, vehicle, seat).into_iter().collect(),
        })
        .collect();
    // A lid that stands open over what is offered here can be shut from
    // here: what lies under it never hides the way to close it (handoff
    // VT1c).
    if !lines.is_empty() {
        for rig in &def.access.interactions[interaction].1 {
            let Some(panel) = under(def, rig).filter(|&panel| panels.0[panel].is_open()) else {
                continue;
            };
            if lines.iter().any(|line| line.deed == Deed::Toggle(panel)) {
                continue;
            }
            lines.extend(lid(vehicle, panel, seat));
        }
    }
    lines
}

/// The line that moves `panel`, as the first interaction that toggles
/// it and is offered to someone in `seat` has it, named for what it
/// moves: "Close: battery box".
fn lid(vehicle: &Found, panel: usize, seat: Option<usize>) -> Option<Offered> {
    let def = vehicle.def;
    def.interactions
        .iter()
        .zip(&def.access.interactions)
        .filter(|(data, _)| {
            data.when.iter().all(|condition| match condition {
                Condition::Outside => seat.is_none(),
                Condition::Inside => seat.is_some(),
                Condition::Seats(seats) => {
                    seat.is_some_and(|seat| seats.contains(&def.seats[seat].id))
                }
            })
        })
        .find_map(|(data, (_, rigs))| {
            let (action, rig) = data
                .actions
                .iter()
                .zip(rigs)
                .find(|(_, rig)| **rig == ActionRig::Toggle(panel))?;
            let mut line = one(action, rig, vehicle, seat)?;
            let name = lower_first(&data.name);
            if !line.verb.to_lowercase().contains(&name.to_lowercase()) {
                line.verb = format!("{}: {name}", line.verb);
            }
            Some(line)
        })
}

/// A name as it reads after a colon: "Driver's seat" as "driver's seat".
pub(super) fn lower_first(name: &str) -> String {
    let mut letters = name.chars();
    match letters.next() {
        Some(first) => first.to_lowercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// What an action that is one line offers.
fn one(
    action: &ActionDef,
    rig: &ActionRig,
    vehicle: &Found,
    seat: Option<usize>,
) -> Option<Offered> {
    let Found {
        def,
        panels,
        occupants,
        controls,
        ..
    } = *vehicle;
    match (action, *rig) {
        (ActionDef::Toggle { open, close, .. }, ActionRig::Toggle(panel)) => {
            let (verb, way) = if panels.0[panel].open {
                (close, Way::Close)
            } else {
                (open, Way::Open)
            };
            Some(Offered {
                deed: Deed::Toggle(panel),
                verb: verb.clone(),
                blocked: panels.barred(def, panel, way, occupants).map(str::to_owned),
            })
        }
        // Each says which seat: a door may lead to two (handoff VT1c).
        (ActionDef::Sit { .. }, ActionRig::Sit(to)) => occupants.is_free(to).then(|| Offered {
            deed: Deed::Sit(to),
            verb: format!(
                "{}: {}",
                if seat.is_some() {
                    "Move here"
                } else {
                    "Get in"
                },
                lower_first(&def.seats[to].name)
            ),
            blocked: panels.seat_refusal(def, to).map(str::to_owned),
        }),
        (ActionDef::Use { verbs, .. }, ActionRig::Use(control)) => {
            let (controls, state) = controls?;
            let (state_of, what) = used(control, controls);
            // Tried on a copy: what would refuse it says so now.
            let seen = Seen { def, state, panels };
            let blocked = operate(what, &mut controls.clone(), &seen).err();
            Some(Offered {
                deed: Deed::Use(what),
                verb: verbs[state_of.min(verbs.len() - 1)].clone(),
                blocked,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::{jeep_def, wreck_def};

    struct Jeep {
        def: &'static VehicleDef,
        pose: VehiclePose,
        panels: Panels,
        seats: Occupants,
        controls: VehicleControls,
        state: EngineState,
    }

    fn jeep() -> Jeep {
        let def = jeep_def();
        Jeep {
            def,
            pose: VehiclePose::rest(def),
            panels: Panels::closed(def),
            seats: Occupants::empty(def),
            controls: VehicleControls::default(),
            state: EngineState::default(),
        }
    }

    impl Jeep {
        fn open(&mut self, panel: &str) {
            let panel = self.def.panel(panel).unwrap();
            self.panels.0[panel].set(true);
            self.panels.0[panel].step(100.0, 1.0);
        }

        fn interaction(&self, id: &str) -> usize {
            self.def
                .interactions
                .iter()
                .position(|interaction| interaction.id == id)
                .unwrap()
        }

        fn shape(&self, name: &str) -> usize {
            self.def
                .collision
                .iter()
                .position(|shape| shape == name)
                .unwrap()
        }

        fn found(&self) -> Found<'_> {
            Found {
                def: self.def,
                pose: &self.pose,
                panels: &self.panels,
                occupants: &self.seats,
                controls: Some((&self.controls, &self.state)),
                parts: None,
                cargo: None,
            }
        }

        fn looked(&self, look: &Look) -> Option<&'static str> {
            resolve(&self.found(), look).map(|(at, _)| self.def.interactions[at].id.as_str())
        }

        fn verbs(&self, id: &str, seat: Option<usize>) -> Vec<String> {
            offered(&self.found(), self.interaction(id), seat)
                .into_iter()
                .map(|offer| offer.verb)
                .collect()
        }
    }

    /// A look from the driver's side, level, straight at the jeep's side.
    fn from_left(height: f32, z: f32) -> Look {
        Look {
            origin: Vec3::new(-2.4, height, z),
            direction: Vec3::X,
            reach: 2.0,
            slack: 0.15,
            shape: None,
            blocked_at: f32::INFINITY,
            seat: None,
        }
    }

    /// The first shape met names the target, and only it.
    #[test]
    fn a_shape_is_found_by_the_first_hit() {
        let jeep = jeep();
        let mut look = from_left(1.2, -0.1);
        look.shape = Some((jeep.shape("col_door_fl"), 1.5));
        look.blocked_at = 1.5;
        assert_eq!(jeep.looked(&look), Some("door_fl"));
        // The tub is nobody's target.
        look.shape = Some((jeep.shape("col_body_tub"), 1.5));
        assert_eq!(jeep.looked(&look), None);
        // Out of reach.
        look.shape = Some((jeep.shape("col_door_fl"), 2.1));
        assert_eq!(jeep.looked(&look), None);
    }

    /// A fuel cap on the quarter panel is found before the panel, from
    /// near and from the limit of reach, and not from beyond it.
    #[test]
    fn a_fuel_cap_beats_the_surface_it_sits_on() {
        let jeep = jeep();
        let cap = jeep
            .pose
            .to_root(jeep.def, jeep.def.model.index("socket_fuel_l").unwrap())
            .translation;
        let quarter = jeep.shape("col_body_quarter_l");
        for off in [0.10, 1.0, 1.95] {
            let mut look = from_left(cap.y, cap.z);
            look.origin.x = cap.x - off;
            look.shape = Some((quarter, off));
            look.blocked_at = off;
            assert_eq!(jeep.looked(&look), Some("fuelcap_l"), "from {off} m");
        }
        let mut look = from_left(cap.y, cap.z);
        look.origin.x = cap.x - 2.4;
        look.shape = Some((quarter, 2.4));
        look.blocked_at = 2.4;
        assert_eq!(jeep.looked(&look), None, "beyond reach");
        // Aimed wide by more than the cap and the slack.
        let mut look = from_left(cap.y + 0.3, cap.z);
        look.origin.x = cap.x - 1.0;
        look.blocked_at = 1.0;
        assert_eq!(jeep.looked(&look), None);
        // Something in the way (a post half a metre off).
        let mut look = from_left(cap.y, cap.z);
        look.origin.x = cap.x - 1.5;
        look.blocked_at = 0.5;
        assert_eq!(jeep.looked(&look), None, "behind something");
    }

    /// The nearest of two targets on the line wins.
    #[test]
    fn the_nearest_target_wins() {
        let mut jeep = jeep();
        jeep.open("door_fl");
        jeep.open("door_fr");
        // Across the cab through both open doors: driver's seat, then
        // the passenger's.
        let seat = seat_at(&jeep, "driver");
        let mut look = from_left(seat.y, seat.z);
        look.reach = 4.0;
        assert_eq!(jeep.looked(&look), Some("seat_driver"));
        // From the other side the passenger seat is the nearer.
        look.origin.x = 2.4;
        look.direction = Vec3::NEG_X;
        assert_eq!(jeep.looked(&look), Some("seat_passenger"));
        // A door in front of the seat is nearer than the seat.
        look.shape = Some((jeep.shape("col_door_fr"), 0.4));
        look.blocked_at = 0.4;
        assert_eq!(jeep.looked(&look), Some("door_fr"));
    }

    fn seat_at(jeep: &Jeep, seat: &str) -> Vec3 {
        super::super::seats::seat_frame(jeep.def, jeep.def.seat(seat).unwrap()).translation
    }

    /// A seat is not offered through a shut door, nor when taken.
    #[test]
    fn a_seat_needs_a_way_in() {
        let mut jeep = jeep();
        let seat = seat_at(&jeep, "driver");
        let mut look = from_left(seat.y, seat.z);
        // The door's shape is nearly on the seat's sphere: the slack
        // alone would let the look through.
        look.blocked_at = 2.4 - 0.883;
        assert_eq!(jeep.looked(&look), None, "the door is shut");
        jeep.open("door_fl");
        assert_eq!(jeep.looked(&look), Some("seat_driver"));
        // The middle of the bench is reached from either rear door.
        let middle = seat_at(&jeep, "rear_middle");
        let mut look = from_left(middle.y, middle.z);
        // Straight down on it, so that no other seat is on the line.
        look.origin = middle + Vec3::Y * 1.5;
        look.direction = Vec3::NEG_Y;
        assert_eq!(jeep.looked(&look), None, "both rear doors are shut");
        jeep.open("door_rr");
        assert_eq!(jeep.looked(&look), Some("seat_rear_middle"));
        // The folding seats through the tailgate.
        let fold = seat_at(&jeep, "fold_left");
        let mut look = from_left(fold.y, fold.z);
        look.origin = Vec3::new(fold.x, fold.y, 3.2);
        look.direction = Vec3::NEG_Z;
        // The shut gate stops the look.
        look.blocked_at = 3.2 - 1.9;
        assert_eq!(jeep.looked(&look), None);
        jeep.open("spare_carrier");
        jeep.open("tailgate");
        look.blocked_at = f32::INFINITY;
        assert_eq!(jeep.looked(&look), Some("seat_fold_left"));
        // Taken, it is not offered.
        let who = World::new().spawn_empty().id();
        jeep.seats
            .take(jeep.def.seat("fold_left").unwrap(), who, 80.0);
        // (The bench beyond it is out of this look's reach.)
        look.reach = 1.5;
        assert_eq!(jeep.looked(&look), None);
    }

    /// Each door leads to its seat, and says so by state.
    #[test]
    fn doors_lead_to_their_seats() {
        let mut jeep = jeep();
        for (door, seat) in [
            ("door_fl", "driver"),
            ("door_fr", "passenger"),
            ("door_rl", "rear_left"),
            ("door_rr", "rear_right"),
        ] {
            let offers = offered(&jeep.found(), jeep.interaction(door), None);
            assert_eq!(offers.len(), 2);
            assert_eq!(
                offers[0].deed,
                Deed::Toggle(jeep.def.panel(door).unwrap()),
                "{door}"
            );
            assert_eq!(offers[0].verb, "Open");
            assert_eq!(offers[1].deed, Deed::Sit(jeep.def.seat(seat).unwrap()));
            assert!(offers[1].verb.starts_with("Get in: "), "{}", offers[1].verb);
        }
        jeep.open("door_fl");
        assert_eq!(
            jeep.verbs("door_fl", None),
            ["Close", "Get in: driver's seat"]
        );
        // From the passenger's seat the driver's door offers the move.
        let passenger = jeep.def.seat("passenger");
        assert_eq!(
            jeep.verbs("door_fl", passenger),
            ["Close", "Move here: driver's seat"]
        );
        // Somebody in the driver's seat: the door is only a door.
        let who = World::new().spawn_empty().id();
        jeep.seats.take(jeep.def.seat("driver").unwrap(), who, 80.0);
        assert_eq!(jeep.verbs("door_fl", None), ["Close"]);
        assert!(jeep.verbs("seat_driver", passenger).is_empty());
        // The driver's own door, from the driver's seat.
        assert_eq!(jeep.verbs("door_fl", jeep.def.seat("driver")), ["Close"]);
    }

    /// The tailgate is refused behind the spare wheel, the windshield is
    /// only folded from outside, and the carrier does not swing in over a
    /// lowered gate.
    #[test]
    fn needs_block_with_their_reason() {
        let mut jeep = jeep();
        let gate = jeep.interaction("tailgate");
        let offer = |jeep: &Jeep| offered(&jeep.found(), gate, None).remove(0);
        assert_eq!(
            offer(&jeep).blocked.as_deref(),
            Some("Spare wheel in the way")
        );
        let (def, tailgate) = (jeep.def, jeep.def.panel("tailgate").unwrap());
        assert_eq!(
            jeep.panels.toggle(def, tailgate),
            Err("Spare wheel in the way")
        );
        jeep.open("spare_carrier");
        assert_eq!(offer(&jeep).blocked, None);
        assert_eq!(jeep.panels.toggle(def, tailgate), Ok(()));
        jeep.panels.0[tailgate].step(100.0, 1.0);
        let carrier = def.panel("spare_carrier").unwrap();
        assert_eq!(jeep.panels.toggle(def, carrier), Err("Tailgate is down"));
        // Closing the gate is never refused.
        assert_eq!(offer(&jeep).verb, "Close");
        assert_eq!(offer(&jeep).blocked, None);

        assert_eq!(jeep.verbs("windshield", None), ["Fold down"]);
        assert!(jeep.verbs("windshield", jeep.def.seat("driver")).is_empty());
        jeep.open("hood");
        let screen = jeep.interaction("windshield");
        let offers = offered(&jeep.found(), screen, None);
        assert_eq!(offers[0].blocked.as_deref(), Some("Hood is open"));
    }

    /// Getting out opens what stands in the way, in order.
    #[test]
    fn the_way_out_opens_in_order() {
        let mut jeep = jeep();
        let (def, tailgate, carrier) = (
            jeep.def,
            jeep.def.panel("tailgate").unwrap(),
            jeep.def.panel("spare_carrier").unwrap(),
        );
        assert!(!jeep.panels.open_through(def, tailgate));
        assert!(jeep.panels.0[carrier].open && !jeep.panels.0[tailgate].open);
        jeep.panels.0[carrier].step(100.0, 1.0);
        assert!(!jeep.panels.open_through(def, tailgate));
        assert!(jeep.panels.0[tailgate].open);
        jeep.panels.0[tailgate].step(100.0, 1.0);
        assert!(jeep.panels.open_through(def, tailgate));
    }

    /// The wreck's three use the same data and code.
    #[test]
    fn the_wreck_offers_its_three() {
        let def = wreck_def();
        let (pose, mut panels, seats) = (
            VehiclePose::rest(def),
            Panels::closed(def),
            Occupants::empty(def),
        );
        // Its own three; the cargo and the three places for tools are
        // every vehicle's (handoff V8).
        let own = def
            .interactions
            .iter()
            .filter(|interaction| !["cargo", "tool"].contains(&interaction.kind.as_str()));
        assert_eq!(own.count(), 3);
        let gate = def.collision.iter().position(|s| s == "col_body_gate");
        let look = Look {
            origin: Vec3::new(0.0, 1.0, 3.0),
            direction: Vec3::NEG_Z,
            reach: 2.0,
            slack: 0.15,
            shape: gate.map(|shape| (shape, 1.1)),
            blocked_at: 1.1,
            seat: None,
        };
        // The spare hangs in front of the gate and is the nearer.
        let spare = pose
            .to_root(def, def.model.index("wheel_spare").unwrap())
            .translation;
        let aimed = Look {
            origin: spare + Vec3::Z * 1.0,
            ..look
        };
        let wreck = |panels: &Panels, look: &Look| {
            let found = Found {
                def,
                pose: &pose,
                panels,
                occupants: &seats,
                controls: None,
                parts: None,
                cargo: None,
            };
            resolve(&found, look).unwrap().0
        };
        let found = wreck(&panels, &aimed);
        assert_eq!(def.interactions[found].id, "spare_carrier");
        let low = Look {
            origin: Vec3::new(-0.6, 0.8, 3.0),
            ..look
        };
        let found = wreck(&panels, &low);
        let offers = |panels: &Panels| {
            let vehicle = Found {
                def,
                pose: &pose,
                panels,
                occupants: &seats,
                controls: None,
                parts: None,
                cargo: None,
            };
            offered(&vehicle, found, None)
        };
        assert_eq!(def.interactions[found].id, "tailgate");
        assert_eq!(
            offers(&panels)[0].blocked.as_deref(),
            Some("Spare wheel in the way")
        );
        let carrier = def.panel("spare_carrier").unwrap();
        panels.0[carrier].set(true);
        panels.0[carrier].step(100.0, 1.0);
        assert_eq!(offers(&panels)[0].blocked, None);
    }

    /// Every control of the dashboard is found from the driver's eyes
    /// when it is looked at, and only it; each says what it would do in
    /// the state it is in. The rear seats are offered none of them.
    #[test]
    fn the_dashboards_controls_are_found_from_the_front_seats() {
        let mut jeep = jeep();
        let driver = jeep.def.seat("driver");
        let eye = seat_at(&jeep, "driver") + Vec3::new(0.0, 0.62, -0.05);
        let controls = [
            ("ctrl_ignition", "Ignition on"),
            ("ctrl_lights", "Lights: dim"),
            ("ctrl_wiper", "Wipers on"),
            ("ctrl_hazard", "Hazards on"),
            ("ctrl_fuel_sel", "Left tank"),
            ("ctrl_choke", "Pull the choke"),
            ("ctrl_throttle", "Pull the hand throttle"),
        ];
        for (id, verb) in controls {
            let node = jeep.def.model.index(id).unwrap();
            let at = jeep.pose.to_root(jeep.def, node).translation;
            let look = Look {
                origin: eye,
                direction: (at - eye).normalize(),
                reach: 2.0,
                slack: 0.15,
                shape: None,
                blocked_at: f32::INFINITY,
                seat: driver,
            };
            assert_eq!(jeep.looked(&look), Some(id));
            assert_eq!(jeep.verbs(id, driver)[0], verb, "{id}");
            assert!(jeep.verbs(id, jeep.def.seat("rear_left")).is_empty());
            assert!(jeep.verbs(id, None).is_empty());
        }
        // The lights are in the passenger's reach; the ignition is not.
        let passenger = jeep.def.seat("passenger");
        assert_eq!(jeep.verbs("ctrl_lights", passenger), ["Lights: dim"]);
        assert!(jeep.verbs("ctrl_ignition", passenger).is_empty());
        // The verbs follow the state.
        jeep.controls.lights = true;
        assert_eq!(jeep.verbs("ctrl_lights", driver), ["Lights: bright"]);
        jeep.controls.high_beam = true;
        assert_eq!(jeep.verbs("ctrl_lights", driver), ["Lights off"]);
        jeep.controls.ignition = true;
        assert_eq!(jeep.verbs("ctrl_ignition", driver), ["Ignition off"]);
        assert_eq!(
            jeep.verbs("ctrl_fuel_sel", driver),
            ["Left tank", "Right tank"]
        );
        // With the windshield down the wipers say why not.
        jeep.open("windshield");
        let wipers = offered(&jeep.found(), jeep.interaction("ctrl_wiper"), driver);
        assert_eq!(wipers[0].blocked.as_deref(), Some("Windshield is down"));
    }

    /// The interact key on a control and that control's key do the same
    /// thing: both are `operate` with the same `Operate`.
    #[test]
    fn a_control_does_by_the_interact_key_what_its_key_does() {
        let jeep = jeep();
        let driver = jeep.def.seat("driver");
        for (id, what) in [
            ("ctrl_ignition", Operate::Ignition),
            ("ctrl_lights", Operate::Lights),
            ("ctrl_wiper", Operate::Wipers),
            ("ctrl_hazard", Operate::Hazard),
        ] {
            let offers = offered(&jeep.found(), jeep.interaction(id), driver);
            assert_eq!(offers[0].deed, Deed::Use(what), "{id}");
            let seen = Seen {
                def: jeep.def,
                state: &jeep.state,
                panels: &jeep.panels,
            };
            let (mut by_key, mut by_hand) = (jeep.controls, jeep.controls);
            let Deed::Use(deed) = offers[0].deed else {
                unreachable!()
            };
            assert_eq!(
                operate(what, &mut by_key, &seen),
                operate(deed, &mut by_hand, &seen)
            );
            assert_eq!(by_key, by_hand);
            assert_ne!(by_key, jeep.controls);
        }
    }

    /// The GAZ-66's cab (handoff VT1) tilts only shut and empty, and
    /// tilted it has no doors to open, no seats to take and no key to
    /// turn; each refusal says why.
    #[test]
    fn a_tilting_cab_moves_only_shut_and_empty() {
        crate::vehicle::tests::on_vehicle("gaz66", || {
            let mut truck = jeep();
            let def = truck.def;
            let (cab, door) = (def.panel("cab").unwrap(), def.panel("door_fl").unwrap());
            let driver = def.seat("driver").unwrap();
            truck.open("door_fl");
            assert_eq!(
                truck.panels.toggle_with(def, cab, &truck.seats),
                Err("Close the doors first")
            );
            assert_eq!(truck.verbs("cab", None), ["Tilt the cab"]);
            let offer = offered(&truck.found(), truck.interaction("cab"), None).remove(0);
            assert_eq!(offer.blocked.as_deref(), Some("Close the doors first"));
            truck.panels.0[door].set(false);
            truck.panels.0[door].step(100.0, 1.0);
            let who = World::new().spawn_empty().id();
            assert!(truck.seats.take(driver, who, 80.0));
            assert_eq!(
                truck.panels.toggle_with(def, cab, &truck.seats),
                Err("Someone is in the cab")
            );
            // The key turns with the cab down.
            let turn = |truck: &Jeep| {
                let seen = crate::vehicle::controls::operate::Seen {
                    def,
                    state: &truck.state,
                    panels: &truck.panels,
                };
                let mut controls = VehicleControls::default();
                crate::vehicle::controls::operate::operate(
                    crate::vehicle::controls::operate::Operate::Ignition,
                    &mut controls,
                    &seen,
                )
                .map(|_| controls.ignition)
            };
            assert_eq!(turn(&truck), Ok(true));
            assert!(truck.seats.leave(who));
            assert_eq!(truck.panels.toggle_with(def, cab, &truck.seats), Ok(()));
            truck.panels.0[cab].step(100.0, 1.0);
            assert_eq!(
                truck.panels.toggle_with(def, door, &truck.seats),
                Err("Cab is tilted")
            );
            assert_eq!(
                truck.panels.seat_refusal(def, driver),
                Some("Cab is tilted")
            );
            assert_eq!(turn(&truck), Err("Cab is tilted".to_owned()));
            // Under it the engine is worked on: the lowered cab hides it.
            assert_eq!(truck.verbs("cab", None), ["Lower the cab"]);
            // Down again it is as it was.
            assert_eq!(truck.panels.toggle_with(def, cab, &truck.seats), Ok(()));
            truck.panels.0[cab].step(100.0, 1.0);
            assert_eq!(truck.panels.seat_refusal(def, driver), None);
            assert_eq!(truck.panels.toggle_with(def, door, &truck.seats), Ok(()));
        });
    }

    /// The benches of both trucks' beds: a bench folds only empty, a
    /// folded one seats nobody, and its seats are got into from the bed
    /// or over a lowered tailgate and by no door.
    #[test]
    fn a_bed_seats_its_riders_on_benches_that_fold_empty() {
        for (id, seats) in [("gaz66", 8), ("ural4320", 12)] {
            crate::vehicle::tests::on_vehicle(id, || {
                let mut truck = jeep();
                let def = truck.def;
                let bench = def.panel("bench_l").unwrap();
                let gate = def.panel("tailgate").unwrap();
                let first = def.seat("bench_1").unwrap();
                let benches = (1..=seats)
                    .filter(|at| def.seat(&format!("bench_{at}")).is_some())
                    .count();
                assert_eq!(benches, seats, "{id}");
                assert!(def.seat(&format!("bench_{}", seats + 1)).is_none());
                let rig = &def.access.seats[first];
                let floor = rig.kinds[0].floor.expect("the first way is the bed's");
                assert!(!rig.kinds[1].opens && rig.kinds[1].floor.is_none());
                assert_eq!((rig.doors[0].0, rig.doors[1].0), (gate, gate));
                let aboard = Vec3::new(0.0, floor + 1.6, rig.doors[0].1.y);
                let behind = Vec3::new(0.0, 1.65, rig.doors[1].1.y);
                // From the ground the shut tailgate is no way in; lowered
                // it is. From the bed there is one either way.
                assert!(!way_in(def, &truck.panels, first, behind), "{id}");
                assert!(way_in(def, &truck.panels, first, aboard), "{id}");
                truck.open("tailgate");
                assert!(way_in(def, &truck.panels, first, behind), "{id}");
                // Someone on the bench: it does not fold.
                let who = World::new().spawn_empty().id();
                assert!(truck.seats.take(first, who, 80.0));
                assert_eq!(
                    truck.panels.toggle_with(def, bench, &truck.seats),
                    Err("Someone is sitting on it")
                );
                assert!(truck.seats.leave(who));
                assert_eq!(truck.panels.toggle_with(def, bench, &truck.seats), Ok(()));
                truck.panels.0[bench].step(100.0, 1.0);
                assert_eq!(
                    truck.panels.seat_refusal(def, first),
                    Some("Bench is folded")
                );
                // The other side's bench is still down.
                let across = def.seat(&format!("bench_{seats}")).unwrap();
                assert_eq!(truck.panels.seat_refusal(def, across), None);
            });
        }
    }
}
