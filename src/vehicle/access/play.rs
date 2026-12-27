/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The checks of handoff VT1c on what a look finds, made on every
//! vehicle file with a real ray against its posed collision shapes: a lid
//! that stands open can be shut, every cab seat is chosen by looking at
//! it, and the key is found from the driver's seat. Each prints what it
//! measured (`cargo test vehicle::access::play -- --nocapture`); the
//! numbers in `docs/decisions/0053-vehicle-fixes-from-play.md` are these.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    panels::posed,
    target::{Deed, Found, Look, offered, resolve},
    *,
};
use crate::{
    inventory::{Definitions as ItemDefs, Items, instance::Holder},
    vehicle::{
        EngineState, Parts, Preset, VehicleControls, VehicleDef, VehiclePose, body,
        controls::Operate,
        definition::access::{ActionRig, TargetRig},
        parts::Handy,
    },
};

/// The eyes of somebody standing on the ground, metres above it.
const STANDING_EYE: f32 = 1.62;
/// The eyes of somebody seated, from the seat's frame: up and ahead.
const SEATED_EYE: Vec3 = Vec3::new(0.0, 0.62, 0.05);
/// The reach of the interact key from the eye (`inventory.ron`, and the
/// eye above the chest), and how far a look may miss (`interact.ron`).
const REACH: f32 = 2.3;
const SLACK: f32 = 0.15;
/// Nobody stands nearer a vehicle's side than this.
const BODY: f32 = 0.35;

/// A vehicle as somebody with empty hands finds it.
struct Scene {
    def: &'static VehicleDef,
    pose: VehiclePose,
    panels: Panels,
    seats: Occupants,
    controls: VehicleControls,
    state: EngineState,
    parts: Parts,
    items: Items,
    item_defs: ItemDefs,
    /// The collision shapes, one for each of the definition's.
    shapes: Vec<Collider>,
}

fn definitions() -> &'static Definitions {
    static DEFS: std::sync::OnceLock<Definitions> = std::sync::OnceLock::new();
    DEFS.get_or_init(Definitions::load)
}

impl Scene {
    fn new(def: &'static VehicleDef) -> Self {
        let shapes = def
            .rig
            .collision
            .iter()
            .enumerate()
            .map(|(at, &node)| {
                let shape = def.model.nodes[node].shape.as_ref().unwrap();
                body::collider(def, shape, &def.collision[at])
            })
            .collect();
        Self {
            def,
            pose: VehiclePose::rest(def),
            panels: Panels::closed(def),
            seats: Occupants::empty(def),
            controls: VehicleControls::default(),
            state: EngineState::default(),
            parts: Parts::new(def, &Preset::Complete),
            items: Items::default(),
            item_defs: ItemDefs::from_repository(),
            shapes,
        }
    }

    /// Opens a panel all the way, its parts with it.
    fn open(&mut self, panel: usize) {
        self.panels.0[panel].set(true);
        self.panels.0[panel].step(100.0, 1.0);
        posed(self.def, &mut self.pose, panel, 1.0);
    }

    /// A look from `origin` at `at`, as the game makes it: on foot the
    /// first thing met names the shape; from a seat the shapes that are
    /// targets are each tried alone.
    fn look(&self, origin: Vec3, at: Vec3, seat: Option<usize>) -> Look {
        let direction = (at - origin).normalize();
        let met = |shape: usize| {
            let placed = self.pose.to_root(self.def, self.def.rig.collision[shape]);
            self.shapes[shape]
                .cast_ray(
                    placed.translation,
                    placed.rotation,
                    origin,
                    direction,
                    REACH,
                    true,
                )
                .map(|(distance, _)| (shape, distance))
        };
        let nearest = |shapes: &mut dyn Iterator<Item = usize>| {
            shapes.filter_map(met).min_by(|a, b| a.1.total_cmp(&b.1))
        };
        let shape =
            match seat {
                None => {
                    let hull = nearest(&mut (0..self.shapes.len()));
                    // The ground is met too.
                    let ground = (direction.y < 0.0).then(|| -origin.y / direction.y);
                    match (hull, ground) {
                        (Some((_, distance)), Some(ground)) if ground < distance => {
                            return Look {
                                origin,
                                direction,
                                reach: REACH,
                                slack: SLACK,
                                shape: None,
                                blocked_at: ground,
                                seat,
                            };
                        }
                        (hull, _) => hull,
                    }
                }
                Some(_) => {
                    let mut targets = self.def.access.interactions.iter().filter_map(
                        |(target, _)| match *target {
                            TargetRig::Shape(shape) => Some(shape),
                            TargetRig::Sphere(..) => None,
                        },
                    );
                    nearest(&mut targets)
                }
            };
        Look {
            origin,
            direction,
            reach: REACH,
            slack: SLACK,
            shape,
            blocked_at: shape.map_or(f32::INFINITY, |(_, distance)| distance),
            seat,
        }
    }

    /// What a look finds and offers.
    fn offers(&self, look: &Look) -> Option<(usize, Vec<target::Offered>)> {
        let hand = Handy {
            items: &self.items,
            defs: &self.item_defs,
            holder: Holder(0),
            near: &[],
            waived: false,
        };
        let found = Found {
            def: self.def,
            pose: &self.pose,
            panels: &self.panels,
            occupants: &self.seats,
            controls: Some((&self.controls, &self.state)),
            parts: Some((&self.parts, &hand)),
            cargo: None,
        };
        let (at, _) = resolve(&found, look)?;
        Some((at, offered(&found, at, look.seat)))
    }

    /// Where a seated body's eyes are.
    fn seated_eye(&self, seat: usize) -> Vec3 {
        let frame = seat_frame(self.def, seat);
        frame.transform_point(Vec3::new(SEATED_EYE.x, SEATED_EYE.y, -SEATED_EYE.z))
    }

    /// The points of an interaction's target, as posed: a sphere's
    /// centre, or a shape's corners and their middle.
    fn points(&self, interaction: usize) -> Vec<Vec3> {
        match self.def.access.interactions[interaction].0 {
            TargetRig::Sphere(node, _, _, offset) => {
                vec![self.pose.to_root(self.def, node).transform_point(offset)]
            }
            TargetRig::Shape(shape) => {
                let node = self.def.rig.collision[shape];
                let placed = self.pose.to_root(self.def, node);
                let aabb = self.shapes[shape].aabb(placed.translation, placed.rotation, 0.0);
                let (low, high) = (aabb.min, aabb.max);
                let mut points = vec![(low + high) * 0.5];
                for corner in 0..8 {
                    let pick = |bit: u32, low: f32, high: f32| {
                        // A little inside the box, where the shape is.
                        let share = if corner >> bit & 1 == 0 { 0.2 } else { 0.8 };
                        low + (high - low) * share
                    };
                    points.push(Vec3::new(
                        pick(0, low.x, high.x),
                        pick(1, low.y, high.y),
                        pick(2, low.z, high.z),
                    ));
                }
                points
            }
        }
    }

    /// The plan of the body at rest: the least and greatest x and z of
    /// its collision shapes.
    fn plan(&self) -> (Vec2, Vec2) {
        let rest = VehiclePose::rest(self.def);
        let mut low = Vec2::splat(f32::INFINITY);
        let mut high = Vec2::splat(f32::NEG_INFINITY);
        for (shape, &node) in self.shapes.iter().zip(&self.def.rig.collision) {
            let placed = rest.to_root(self.def, node);
            let aabb = shape.aabb(placed.translation, placed.rotation, 0.0);
            low = low.min(aabb.min.xz());
            high = high.max(aabb.max.xz());
        }
        (low, high)
    }
}

/// Every panel that anything toggles, and the interactions that could
/// shut it: those that toggle it and those of what lies under it.
fn lids(def: &VehicleDef) -> Vec<(usize, Vec<usize>)> {
    let mut lids: Vec<(usize, Vec<usize>)> = Vec::new();
    for (at, (_, actions)) in def.access.interactions.iter().enumerate() {
        for action in actions {
            let panel = match *action {
                ActionRig::Toggle(panel) => Some(panel),
                ActionRig::Slot(slot) => def.rig.fittings.slots[slot].panel,
                ActionRig::Fill(_, panel) => panel,
                _ => None,
            };
            let Some(panel) = panel else { continue };
            match lids.iter_mut().find(|(lid, _)| *lid == panel) {
                Some((_, with)) => with.push(at),
                None => lids.push((panel, vec![at])),
            }
        }
    }
    lids.retain(|(panel, _)| {
        def.access
            .interactions
            .iter()
            .any(|(_, actions)| actions.contains(&ActionRig::Toggle(*panel)))
    });
    lids
}

/// A panel that stands open can be shut: from the ground beside the
/// vehicle, or failing that from a seat, a look finds something that
/// offers to close it (handoff VT1c, step 1). Walks every vehicle file.
#[test]
fn every_open_lid_can_be_shut() {
    let mut failed = Vec::new();
    for (_, def) in definitions().iter() {
        // The definitions live as long as the tests.
        let def: &'static VehicleDef = def;
        for (panel, with) in lids(def) {
            let mut scene = Scene::new(def);
            scene.open(panel);
            let shuts = |scene: &Scene, look: &Look| {
                scene.offers(look).is_some_and(|(_, offers)| {
                    offers
                        .iter()
                        .any(|offer| offer.deed == Deed::Toggle(panel) && offer.blocked.is_none())
                })
            };
            let aims: Vec<Vec3> = with.iter().flat_map(|&at| scene.points(at)).collect();
            // From the ground, on a grid round the body.
            let (low, high) = scene.plan();
            let (mut stands, mut good) = (0, 0);
            let mut x = low.x - 1.6;
            while x <= high.x + 1.6 {
                let mut z = low.y - 1.6;
                while z <= high.y + 1.6 {
                    let outside = x < low.x - BODY
                        || x > high.x + BODY
                        || z < low.y - BODY
                        || z > high.y + BODY;
                    let eye = Vec3::new(x, STANDING_EYE, z);
                    let near: Vec<&Vec3> = aims
                        .iter()
                        .filter(|aim| aim.distance(eye) < REACH)
                        .collect();
                    if outside && !near.is_empty() {
                        stands += 1;
                        if near
                            .iter()
                            .any(|&&aim| shuts(&scene, &scene.look(eye, aim, None)))
                        {
                            good += 1;
                        }
                    }
                    z += 0.2;
                }
                x += 0.2;
            }
            // From the seats.
            let seated = (0..def.seats.len())
                .filter(|&seat| {
                    let eye = scene.seated_eye(seat);
                    aims.iter()
                        .any(|&aim| shuts(&scene, &scene.look(eye, aim, Some(seat))))
                })
                .count();
            println!(
                "{:16} {:18} shut from {good:3} of {stands:3} places on the ground, from {seated} seats",
                def.id, def.panels[panel].id
            );
            // More than a spot or two to stand on, or a seat.
            if good < 4 && seated == 0 {
                failed.push(format!("{} {}", def.id, def.panels[panel].id));
            }
        }
    }
    assert!(failed.is_empty(), "cannot be shut: {failed:?}");
}

/// The seats somebody gets into through a door, and the doors' panels.
fn cab_seats(def: &VehicleDef) -> Vec<usize> {
    (0..def.seats.len())
        .filter(|&seat| {
            let rig = &def.access.seats[seat];
            !rig.kinds.is_empty() && rig.kinds.iter().all(|kind| kind.floor.is_none())
        })
        .collect()
}

/// The first seat a look offers, and how its line reads.
fn seat_offered(scene: &Scene, look: &Look) -> Option<(usize, String)> {
    let (_, offers) = scene.offers(look)?;
    offers.into_iter().find_map(|offer| match offer.deed {
        Deed::Sit(seat) => Some((seat, offer.verb)),
        _ => None,
    })
}

/// Every seat in a cab is chosen by looking at it: from where its door
/// is stood at, and from each seat beside it, a look at the seat's
/// socket offers that seat by its name and no other first (handoff
/// VT1c, step 2).
#[test]
fn every_cab_seat_is_chosen_by_looking_at_it() {
    let mut failed = Vec::new();
    for id in ["uaz469", "gaz66", "ural4320"] {
        let defs = definitions();
        let def: &'static VehicleDef = defs.get(defs.find(id).unwrap());
        let seats = cab_seats(def);
        for &seat in &seats {
            let socket = VehiclePose::rest(def)
                .to_root(def, def.access.seats[seat].node)
                .translation;
            let name = &def.seats[seat].name;
            // From outside each of its doors, the door open.
            for &(panel, stand) in &def.access.seats[seat].doors {
                let mut scene = Scene::new(def);
                scene.open(panel);
                let eye = Vec3::new(stand.x, STANDING_EYE, stand.y);
                let got = seat_offered(&scene, &scene.look(eye, socket, None));
                let wanted = format!("Get in: {}", target::lower_first(name));
                let look = scene.look(eye, socket, None);
                println!(
                    "{id:9} {:12} from the open {:10} {:.2} m off: {got:?} ({} past {:?})",
                    def.seats[seat].id,
                    def.panels[panel].id,
                    eye.distance(socket),
                    scene
                        .offers(&look)
                        .map_or("nothing", |(at, _)| def.interactions[at].id.as_str()),
                    look.shape
                        .map(|(shape, distance)| (def.collision[shape].as_str(), distance)),
                );
                // Something of the vehicle's own that stands shut in
                // front of the seat (the jeep's other door, its spare
                // wheel's carrier) is rightly found first.
                let behind = look
                    .shape
                    .is_some_and(|(_, distance)| distance < eye.distance(socket) - 0.30 - SLACK);
                if got != Some((seat, wanted)) && !behind {
                    failed.push(format!(
                        "{id} {} through {}",
                        def.seats[seat].id, def.panels[panel].id
                    ));
                }
            }
            // From each seat beside it.
            for &from in &seats {
                let other = VehiclePose::rest(def)
                    .to_root(def, def.access.seats[from].node)
                    .translation;
                if from == seat || other.distance(socket) > 1.3 {
                    continue;
                }
                let scene = Scene::new(def);
                let eye = scene.seated_eye(from);
                let got = seat_offered(&scene, &scene.look(eye, socket, Some(from)));
                let wanted = format!("Move here: {}", target::lower_first(name));
                println!(
                    "{id:9} {:12} from the {:12}: {got:?}",
                    def.seats[seat].id, def.seats[from].id
                );
                if got != Some((seat, wanted)) {
                    failed.push(format!(
                        "{id} {} from {}",
                        def.seats[seat].id, def.seats[from].id
                    ));
                }
            }
        }
    }
    assert!(failed.is_empty(), "not offered: {failed:?}");
}

/// The key is found from the driver's seat: a look from the driver's
/// eyes at the key offers the ignition, the look is inside what the
/// seated view allows, and it is still found a hand's breadth off
/// (handoff VT1c, step 3). Prints the numbers.
#[test]
fn the_key_is_found_from_the_drivers_seat() {
    for id in ["uaz469", "gaz66", "ural4320"] {
        let defs = definitions();
        let def: &'static VehicleDef = defs.get(defs.find(id).unwrap());
        let scene = Scene::new(def);
        let driver = def.seat("driver").unwrap();
        let (key, (node, exact)) = def
            .access
            .interactions
            .iter()
            .enumerate()
            .find_map(|(at, (target, actions))| {
                let ignition = actions.iter().any(|action| {
                    matches!(action, ActionRig::Use(control)
                        if format!("{control:?}") == "Ignition")
                });
                match *target {
                    TargetRig::Sphere(node, _, exact, _) if ignition => Some((at, (node, exact))),
                    _ => None,
                }
            })
            .unwrap_or_else(|| panic!("{id} has no key to look at"));
        let at = scene.pose.to_root(def, node).translation;
        let eye = scene.seated_eye(driver);
        let frame = seat_frame(def, driver);
        // The look in the seat's own frame: x to its right, -z ahead.
        let local = frame.rotation.inverse() * (at - eye).normalize();
        let yaw = local.x.atan2(-local.z).to_degrees();
        let pitch = local.y.asin().to_degrees();
        let limits = def.seating.unwrap().first_person;
        let ignites = |look: &Look| {
            scene.offers(look).and_then(|(found, offers)| {
                offers
                    .iter()
                    .any(|offer| offer.deed == Deed::Use(Operate::Ignition))
                    .then_some(found)
            })
        };
        let straight = scene.look(eye, at, Some(driver));
        let found = scene.offers(&straight).map(|(found, _)| found);
        println!(
            "{id:9} key {:.2} m from the eye, {yaw:+.0} deg to the right, {pitch:+.0} deg up \
             (the view turns {:.0} either way, {:.0} down, {:.0} up): finds {:?}",
            eye.distance(at),
            limits.yaw,
            limits.pitch.0,
            limits.pitch.1,
            found.map(|found| def.interactions[found].id.as_str()),
        );
        assert_eq!(ignites(&straight), Some(key), "{id}: the look at the key");
        assert!(
            yaw.abs() < limits.yaw && pitch > limits.pitch.0 && pitch < limits.pitch.1,
            "{id}: the key is outside the seated view"
        );
        // A look that misses it by 5 cm any way still finds it or
        // nothing that is not the key's neighbour: count how many do.
        let side = (at - eye).cross(Vec3::Y).normalize();
        let up = side.cross(at - eye).normalize();
        let near = [side, -side, up, -up]
            .into_iter()
            .filter(|&way| ignites(&scene.look(eye, at + way * 0.05, Some(driver))) == Some(key))
            .count();
        println!("{id:9} found from {near} of 4 looks that miss it by 5 cm");
        // The jeep's key is found by the look that is on it, as its
        // other switches are: nobody reported it.
        assert!(exact || near >= 2, "{id}: the key is too hard to hit");
    }
}
