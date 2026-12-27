/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The checks of handoff V8 that need no physics: what goes into a
//! vehicle's cargo and comes out, by a drag, by loading from the hands
//! and by carrying; that nothing is made or lost; when the cargo is
//! shut on somebody; the tailgate's rule on every vehicle and wreck;
//! the places for tools; and work done with the vehicle's own tools.
//! What the load does to the body on its wheels is
//! `vehicle::tests::handling::cargo`.

use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;

use super::*;
use crate::{
    inventory::{
        actions::{ActionId, commit, hand_over},
        placement::{Dest, Move, apply},
        storage::{Grid, Ground, View},
    },
    vehicle::{
        Occupants, Parts,
        access::{self, Deed, Found, offered, seats::loaded},
        parts::{
            Handy, Job,
            work::{Bench, Event, advance, fit, in_vehicle, jack_offers, remove, slot_offers},
        },
        vehicle,
    },
};

const WHO: Holder = Holder(0);
const VEHICLES: [&str; 6] = [
    "uaz469",
    "uaz469_wreck",
    "gaz66",
    "gaz66_wreck",
    "ural4320",
    "ural4320_wreck",
];
const JACK: &str = "VEH_TOOL_JACK";
const ROLL: &str = "VEH_TOOL_WRENCH_SET";
const LUG: &str = "VEH_TOOL_LUG_WRENCH";
const BIG_WHEEL: &str = "VEH_PART_WHEEL_URAL4320";

/// Vehicles and somebody who carries things, with the vehicles' cargo
/// and what they are got into by, and nothing drawn or simulated.
struct Lot {
    app: App,
    who: Entity,
}

impl Lot {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(Definitions::load())
            .insert_resource(ItemDefs::from_repository())
            .insert_resource(Items::default());
        // The panels and seats come with each vehicle here: what moves
        // them asks the physics, which this lot is without.
        super::build(&mut app);
        let who = app
            .world_mut()
            .spawn((WHO, Ground::default(), Transform::default()))
            .id();
        let mut lot = Self { app, who };
        lot.stand(Vec3::new(0.0, 0.0, 3.0));
        lot
    }

    /// Stands whoever carries at `feet`.
    fn stand(&mut self, feet: Vec3) {
        self.app
            .world_mut()
            .entity_mut(self.who)
            .insert(HolderPose {
                eye: feet + Vec3::Y * 1.65,
                chest: feet + Vec3::Y * 1.3,
                feet,
                yaw: 0.0,
            });
    }

    fn spawn(&mut self, id: &str, preset: Option<Preset>) -> Entity {
        let world = self.app.world_mut();
        let defs = world.resource::<Definitions>();
        let def = defs.find(id).unwrap();
        let bundle = (
            vehicle(defs, def, 0, Transform::default()),
            Panels::closed(defs.get(def)),
            Occupants::empty(defs.get(def)),
        );
        let entity = match preset {
            // It comes with the vehicle, as the game spawns it.
            Some(preset) => world.spawn((bundle, Fitout(preset))).id(),
            None => world.spawn(bundle).id(),
        };
        self.app.update();
        entity
    }

    fn def(&self, vehicle: Entity) -> VehicleDef {
        let world = self.app.world();
        let def = world.get::<Vehicle>(vehicle).unwrap().def;
        world.resource::<Definitions>().get(def).clone()
    }

    fn cargo(&self, vehicle: Entity) -> &Cargo {
        self.app.world().get::<Cargo>(vehicle).unwrap()
    }

    fn items(&mut self) -> Mut<'_, Items> {
        self.app.world_mut().resource_mut::<Items>()
    }

    /// Runs `what` on the inventory with the items' definitions.
    fn with<T>(&mut self, what: impl FnOnce(&mut Items, &ItemDefs) -> T) -> T {
        self.app
            .world_mut()
            .resource_scope(|world, mut items: Mut<Items>| {
                what(&mut items, world.resource::<ItemDefs>())
            })
    }

    fn set_panel(&mut self, vehicle: Entity, panel: &str, open: bool) {
        let at = self.def(vehicle).panel(panel).unwrap();
        let mut panels = self.app.world_mut().get_mut::<Panels>(vehicle).unwrap();
        panels.0[at].set(open);
        panels.0[at].step(100.0, 1.0);
    }

    fn panels(&self, vehicle: Entity) -> Panels {
        self.app.world().get::<Panels>(vehicle).unwrap().clone()
    }

    fn hold(&mut self, vehicle: Entity) -> Hold {
        let def = self.def(vehicle);
        self.with(|items, defs| Hold::of(&def, items, defs, vehicle, WHO, Vec3::ZERO, 0.0).unwrap())
    }

    fn models(&mut self, vehicle: Entity) -> Vec<(usize, Transform)> {
        let world = self.app.world_mut();
        let mut found: Vec<_> = world
            .query::<(&StowedModel, &Transform, &ChildOf)>()
            .iter(world)
            .filter(|(.., parent)| parent.parent() == vehicle)
            .map(|(model, at, _)| (model.place, *at))
            .collect();
        found.sort_by_key(|(place, _)| *place);
        found
    }

    fn said<M: Message + Clone>(&mut self) -> Vec<M> {
        self.app
            .world_mut()
            .resource_mut::<Messages<M>>()
            .drain()
            .collect()
    }
}

/// The lines the selector shows at one of a vehicle's interactions to
/// somebody outside it.
fn lines(
    def: &VehicleDef,
    panels: &Panels,
    hold: &Hold,
    interaction: &str,
) -> Vec<access::target::Offered> {
    let pose = VehiclePose::rest(def);
    let seats = Occupants::empty(def);
    let found = Found {
        def,
        pose: &pose,
        panels,
        occupants: &seats,
        controls: None,
        parts: None,
        cargo: Some(hold),
    };
    let at = def
        .interactions
        .iter()
        .position(|data| data.id == interaction)
        .unwrap_or_else(|| panic!("{} has no {interaction}", def.id));
    offered(&found, at, None)
}

/// A store as a vehicle's definition makes it, and somebody's inventory
/// beside it, without a world.
struct Yard {
    def: VehicleDef,
    items: Items,
    defs: ItemDefs,
    ground: Ground,
    store: StoreId,
}

impl Yard {
    fn new(id: &str) -> Self {
        let vehicles = Definitions::load();
        let def = vehicles.get(vehicles.find(id).unwrap()).clone();
        let defs = ItemDefs::from_repository();
        let mut items = Items::default();
        let id = StoreId(5);
        items.add_store(id, store(&def, &defs).unwrap());
        Self {
            def,
            items,
            defs,
            ground: Ground::default(),
            store: id,
        }
    }

    fn view(&self) -> View<'_> {
        View {
            items: &self.items,
            defs: &self.defs,
            ground: &self.ground,
            holder: WHO,
        }
    }

    fn data(&self) -> &CargoDef {
        self.def.cargo.as_ref().unwrap()
    }

    fn bed(&self) -> Grid {
        Grid::Store {
            store: self.store,
            compartment: 0,
        }
    }

    fn place(&self, id: &str) -> Grid {
        Grid::Store {
            store: self.store,
            compartment: self.data().stow_compartment(self.data().stow(id).unwrap()),
        }
    }

    fn lying(&mut self, id: &str) -> ItemId {
        let def = self.defs.find(id).unwrap_or_else(|| panic!("no {id}"));
        let made = self.items.create(&self.defs, def, 0, Location::World);
        self.ground.admit(&self.items, &self.defs, made);
        made
    }

    fn to(&mut self, id: ItemId, grid: Grid, x: i32, y: i32, turns: u8) -> Result<(), Reject> {
        let moves = [Move {
            id,
            to: Dest::Cell(grid, x, y),
            turns,
        }];
        apply(&mut self.items, &self.defs, &mut self.ground, WHO, &moves)
    }

    /// Dragged to the first place in the bed that takes it.
    fn into_bed(&mut self, id: ItemId) -> Result<(), Reject> {
        let (grid, x, y, turns) = self.items.place_in_store(
            &self.defs,
            id,
            self.store,
            &self.data().open_compartments(),
        )?;
        self.to(id, grid, i32::from(x), i32::from(y), turns)
    }

    /// Loaded from wherever it is, as the interact key does it.
    fn load(&mut self, id: ItemId) -> Result<(), Reject> {
        let places = self.data().open_compartments();
        self.items
            .stow(&self.defs, id, self.store, &places)
            .map(|_| ())
    }

    /// Dragged to the first free place on the ground.
    fn onto_ground(&mut self, id: ItemId) -> Result<(), Reject> {
        let (grid, x, y) = self
            .view()
            .room(id, &[Grid::Ground], None)
            .ok_or(Reject::NoSpace)?;
        let turns = self.items.get(id).map_or(0, |item| item.turns);
        self.to(id, grid, i32::from(x), i32::from(y), turns)
    }

    fn act(&mut self, id: ItemId, action: ActionId) -> Result<(), Reject> {
        commit(
            &mut self.items,
            &self.defs,
            &mut self.ground,
            WHO,
            id,
            action,
        )
    }

    fn load_kg(&self) -> f32 {
        self.items.store_weight(&self.defs, self.store, true)
    }

    /// Nothing in the store overlaps or hangs over an edge, and its
    /// compartments hold no more than its limit.
    fn sound(&self) {
        let found = self.items.store(self.store).unwrap();
        let mut taken: Vec<(u8, (i32, i32, i32, i32))> = Vec::new();
        for (compartment, id) in self.items.in_store(self.store) {
            let Some(Location::Cell(_, x, y)) = self.items.get(id).map(|item| item.loc) else {
                panic!("{id:?} is in the store and in no cell");
            };
            let (w, h) = self.items.footprint(&self.defs, id);
            let size = found.compartments[usize::from(compartment)].size;
            assert!(x + w <= size.0 && y + h <= size.1, "{id:?} hangs over");
            let rect = (i32::from(x), i32::from(y), i32::from(w), i32::from(h));
            for (other, there) in &taken {
                assert!(
                    *other != compartment || !crate::inventory::storage::overlap(rect, *there),
                    "{id:?} lies on another"
                );
            }
            taken.push((compartment, rect));
        }
        assert!(self.load_kg() <= found.limit_kg + 1e-3);
    }
}

/// Every kind of item there is goes into a vehicle's cargo and comes out
/// again by a drag; what is carried in both hands goes in by loading it
/// from the hands and comes out into them by Carry.
#[test]
fn every_kind_goes_in_and_comes_out() {
    let mut yard = Yard::new("ural4320");
    assert!(yard.items.open_store(WHO, yard.store));
    let kinds: Vec<(String, bool)> = yard
        .defs
        .iter()
        .map(|(_, def)| (def.id.clone(), def.carried_by_hand()))
        .collect();
    assert!(kinds.len() > 50);
    let (mut by_hand, mut hands_only) = (0, 0);
    for (kind, carried) in &kinds {
        let before = yard.items.len();
        let id = yard.lying(kind);
        let made = yard.items.len() - before;
        // By a drag: in, and out onto the ground.
        assert_eq!(yard.into_bed(id), Ok(()), "{kind} in");
        assert_eq!(yard.items.stored(id), Some((yard.store, 0)), "{kind}");
        yard.sound();
        assert_eq!(yard.onto_ground(id), Ok(()), "{kind} out");
        assert_eq!(yard.items.get(id).unwrap().loc, Location::World, "{kind}");
        if *carried {
            by_hand += 1;
            let stows = yard.defs.get(yard.items.get(id).unwrap().def).stows();
            hands_only += usize::from(!stows);
            // Picked up in both hands and loaded from them.
            assert_eq!(yard.act(id, ActionId::Carry), Ok(()), "{kind} picked up");
            assert_eq!(yard.items.in_hands(WHO), Some(id));
            assert_eq!(yard.load(id), Ok(()), "{kind} loaded");
            assert_eq!(yard.items.in_hands(WHO), None, "{kind}");
            assert_eq!(yard.items.stored(id), Some((yard.store, 0)), "{kind}");
            // And carried out of the window.
            assert_eq!(yard.act(id, ActionId::Carry), Ok(()), "{kind} carried out");
            assert_eq!(yard.items.in_hands(WHO), Some(id), "{kind}");
            assert_eq!(yard.act(id, ActionId::PutDown), Ok(()), "{kind} put down");
        }
        assert_eq!(yard.items.len() - before, made, "{kind}: none made or lost");
        // Out of the way of the next.
        yard.ground.forget(id);
    }
    println!(
        "{} kinds in and out by a drag; {by_hand} of them by Load and Carry, {hands_only} carried by hand only",
        kinds.len()
    );
    assert!(hands_only > 0, "a wheel goes nowhere but the hands");
}

/// The cells end at the compartment's edge, and a full bed says so:
/// four of the jeep's wheels fill its depth, and a fifth has no room.
#[test]
fn the_bed_has_edges_and_fills() {
    let mut yard = Yard::new("uaz469");
    yard.items.open_store(WHO, yard.store);
    let wheel = "VEH_PART_WHEEL_UAZ469";
    let first = yard.lying(wheel);
    let bed = yard.bed();
    assert_eq!(yard.data().compartments[0].cells, (10, 8));
    for (x, y) in [(7, 0), (0, 5), (-1, 0), (10, 8)] {
        assert!(yard.to(first, bed, x, y, 0).is_err(), "at {x}, {y}");
    }
    assert_eq!(
        yard.to(first, bed, 6, 4, 0),
        Ok(()),
        "against the far corner"
    );
    for _ in 0..3 {
        let next = yard.lying(wheel);
        assert_eq!(yard.into_bed(next), Ok(()));
    }
    yard.sound();
    // The fifth wheel: where one lies already, and nowhere at all.
    let fifth = yard.lying(wheel);
    assert!(yard.to(fifth, bed, 0, 0, 0).is_err());
    assert_eq!(yard.into_bed(fifth), Err(Reject::NoRoom));
    assert_eq!(Reject::NoRoom.text(), "No room");
    // In the hands at the tailgate it is refused with the same words.
    assert_eq!(yard.act(fifth, ActionId::Carry), Ok(()));
    assert_eq!(yard.load(fifth), Err(Reject::NoRoom));
    assert_eq!(yard.items.in_hands(WHO), Some(fifth), "still in the hands");
}

/// The compartments take the payload and no more, by any way in; the
/// tools in their places are not counted.
#[test]
fn the_payload_is_the_limit() {
    let mut yard = Yard::new("uaz469");
    yard.items.open_store(WHO, yard.store);
    // Four of the three-axle truck's wheels are the jeep's 600 kg.
    for _ in 0..4 {
        let wheel = yard.lying(BIG_WHEEL);
        assert_eq!(yard.into_bed(wheel), Ok(()));
    }
    assert!(
        (yard.load_kg() - 600.0).abs() < 1e-3,
        "{} kg",
        yard.load_kg()
    );
    let plug = yard.lying("VEH_PART_PLUG_SPARK");
    assert_eq!(yard.into_bed(plug), Err(Reject::TooHeavy));
    let bed = yard.bed();
    assert_eq!(yard.to(plug, bed, 8, 0, 0), Err(Reject::TooHeavy));
    assert_eq!(yard.load(plug), Err(Reject::TooHeavy));
    assert_eq!(Reject::TooHeavy.text(), "Too heavy");
    // A tool in its place is the vehicle's own.
    let jack = yard.lying(JACK);
    let place = yard.place("jack");
    assert_eq!(yard.to(jack, place, 0, 0, 0), Ok(()));
    let all = yard.items.store_weight(&yard.defs, yard.store, false);
    assert!(all > 600.0 && (yard.load_kg() - 600.0).abs() < 1e-3);
    // With a wheel out the plug goes in.
    let (_, wheel) = yard.items.in_store(yard.store).next().unwrap();
    assert_eq!(yard.onto_ground(wheel), Ok(()));
    assert_eq!(yard.into_bed(plug), Ok(()));
    yard.sound();
}

/// A long seeded shuffle between the ground, the pockets, the hands,
/// the bed and the tools' places: every instance there was is still
/// there, once, and the store is sound after every move.
#[test]
fn a_long_shuffle_makes_and_loses_nothing() {
    let mut yard = Yard::new("gaz66");
    yard.items.open_store(WHO, yard.store);
    let kinds: Vec<String> = yard
        .defs
        .iter()
        .map(|(_, def)| def.id.clone())
        .enumerate()
        .filter(|(at, id)| at % 6 == 0 || id.starts_with("VEH_"))
        .map(|(_, id)| id)
        .collect();
    let mut ids = Vec::new();
    for kind in &kinds {
        ids.push(yard.lying(kind));
    }
    let census = |yard: &Yard| -> Vec<(ItemId, u16)> {
        let mut all: Vec<_> = yard
            .items
            .iter()
            .map(|item| (item.id, item.def.0))
            .collect();
        all.sort();
        all
    };
    let before = census(&yard);
    let mut seed = 0x5eed_cafe_u32;
    let mut next = |below: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) % below
    };
    let (mut done, mut refused) = (0, 0);
    let places: Vec<Grid> = ["jack", "tool_roll", "wheel_wrench"]
        .into_iter()
        .map(|id| yard.place(id))
        .collect();
    for _ in 0..4000 {
        let id = ids[next(ids.len() as u32) as usize];
        let outcome = match next(7) {
            0 => yard.into_bed(id),
            1 => {
                let (x, y) = (next(18) as i32, next(14) as i32);
                let bed = yard.bed();
                yard.to(id, bed, x, y, next(2) as u8)
            }
            2 => yard.to(id, places[next(3) as usize], 0, 0, 0),
            3 => yard.onto_ground(id),
            4 => {
                let room = yard.view().room(id, &yard.view().pockets(), None);
                match room {
                    Some((grid, x, y)) => yard.to(id, grid, i32::from(x), i32::from(y), 0),
                    None => Err(Reject::NoSpace),
                }
            }
            5 => yard.act(id, ActionId::Carry),
            _ => match yard.items.in_hands(WHO) {
                Some(held) => yard.load(held),
                None => Err(Reject::NoItems),
            },
        };
        match outcome {
            Ok(()) => done += 1,
            Err(_) => refused += 1,
        }
        // What was put down or dropped lies in reach again.
        for &id in &ids {
            if yard
                .items
                .get(id)
                .is_some_and(|item| item.loc == Location::World)
            {
                yard.ground.admit(&yard.items, &yard.defs, id);
            }
        }
        yard.sound();
        assert_eq!(census(&yard), before);
    }
    println!(
        "{} instances of {} kinds, 4000 moves: {done} done, {refused} refused, {} in the store at the end",
        before.len(),
        kinds.len(),
        yard.items.in_store(yard.store).count()
    );
    assert!(
        done > 500 && refused > 100,
        "{done} done, {refused} refused"
    );
    assert!(yard.items.in_store(yard.store).count() > 0);
}

/// The eyes of somebody standing behind a vehicle, and of somebody
/// standing on its floor, in its frame.
fn eyes(def: &VehicleDef) -> (Vec3, Option<Vec3>) {
    let cargo = def.cargo.as_ref().unwrap();
    let at = def.rig.cargo.at;
    (
        Vec3::new(0.0, 1.65, at.z + cargo.reach - 0.5),
        cargo.floor.map(|floor| Vec3::new(0.0, floor + 1.65, at.z)),
    )
}

/// The cargo is got at from the ground while the tailgate is open, and
/// on the trucks from the bed whatever the tailgate does; shut, the line
/// is there and says "Open the tailgate". A wreck's fallen tailgate is
/// always open, and one that lies down at rest is shut when raised.
#[test]
fn the_tailgate_rule_on_every_vehicle() {
    let vehicles = Definitions::load();
    for id in VEHICLES {
        let def = vehicles.get(vehicles.find(id).unwrap());
        let cargo = def.cargo.as_ref().unwrap();
        let (behind, aboard) = eyes(def);
        let shut = Panels::closed(def);
        let gate = def.rig.cargo.panel;
        let open_at_rest = gate.is_none() || cargo.lies_open;
        assert_eq!(
            barred(def, &shut, behind, 0.0),
            (!open_at_rest).then(|| "Open the tailgate".to_owned()),
            "{id} at rest"
        );
        let mut other = shut.clone();
        if let Some(gate) = gate {
            other.0[gate].set(true);
            // On its way it is neither.
            other.0[gate].step(0.01, 1.0);
            assert!(barred(def, &other, behind, 0.0).is_some(), "{id} moving");
            other.0[gate].step(100.0, 1.0);
            assert_eq!(
                barred(def, &other, behind, 0.0).is_some(),
                cargo.lies_open,
                "{id} with its tailgate the other way"
            );
        }
        // The tailgate as it lets the cargo be got at.
        let open = if cargo.lies_open { &shut } else { &other };
        // From the bed, whatever the tailgate does.
        assert_eq!(
            aboard.is_some(),
            id.starts_with("gaz66") || id.starts_with("ural"),
            "{id}"
        );
        if let Some(aboard) = aboard {
            for panels in [&shut, &other] {
                assert_eq!(barred(def, panels, aboard, 0.0), None, "{id} from the bed");
            }
        }
        // Not while it goes faster than a walk.
        assert_eq!(barred(def, open, behind, 4.9), None, "{id}");
        assert_eq!(
            barred(def, open, behind, 5.1).as_deref(),
            Some(MOVING),
            "{id}"
        );
        // The selector's lines say the same.
        let mut hold = Hold {
            eye: behind,
            places: vec![(false, false); cargo.stowage.len()],
            ..default()
        };
        let at_rest = lines(def, &shut, &hold, "cargo");
        assert_eq!(at_rest[0].deed, Deed::Cargo, "{id}");
        assert_eq!(at_rest[0].verb, "Cargo", "{id}");
        assert_eq!(
            at_rest[0].blocked.as_deref(),
            (!open_at_rest).then_some("Open the tailgate"),
            "{id}"
        );
        // With something in both hands Load comes first; what would
        // refuse it is said.
        hold.carried = Some(None);
        let loading = lines(def, open, &hold, "cargo");
        assert_eq!(
            loading
                .iter()
                .map(|line| line.deed)
                .take(2)
                .collect::<Vec<_>>(),
            [Deed::Load, Deed::Cargo],
            "{id}"
        );
        assert_eq!(loading[0].blocked, None, "{id}");
        hold.carried = Some(Some("No room"));
        assert_eq!(
            lines(def, open, &hold, "cargo")[0].blocked.as_deref(),
            Some("No room"),
            "{id}"
        );
        // The tailgate itself offers the cargo too, where it is a thing
        // to look at.
        if def.interactions.iter().any(|data| data.id == "tailgate") {
            let lines = lines(def, open, &hold, "tailgate");
            assert!(lines.iter().any(|line| line.deed == Deed::Cargo), "{id}");
            assert!(
                lines
                    .iter()
                    .any(|line| matches!(line.deed, Deed::Toggle(_))),
                "{id}"
            );
        }
        // What is behind an open tailgate can shut it (handoff VT1c).
        if let Some(gate) = gate.filter(|_| !cargo.lies_open) {
            let lines = lines(def, open, &hold, "cargo");
            let close = lines
                .iter()
                .find(|line| line.deed == Deed::Toggle(gate))
                .unwrap_or_else(|| panic!("{id}: the cargo offers no way to shut its tailgate"));
            assert!(
                close.verb.to_lowercase().contains("tailgate"),
                "{id}: {}",
                close.verb
            );
        }
    }
}

/// An open cargo is shut on whoever walks off, on whoever's vehicle
/// moves off and when its tailgate is shut, and they are told why.
#[test]
fn the_cargo_shuts_by_itself() {
    let mut lot = Lot::new();
    for id in ["uaz469", "gaz66", "ural4320", "ural4320_wreck"] {
        let vehicle = lot.spawn(id, None);
        let def = lot.def(vehicle);
        let cargo = def.cargo.clone().unwrap();
        let store = store_of(vehicle);
        let behind = def.rig.cargo.at.with_y(0.0) + Vec3::Z * (cargo.reach - 0.8);
        lot.set_panel(vehicle, "tailgate", !cargo.lies_open);
        lot.stand(behind);
        let open = |lot: &mut Lot| {
            assert!(lot.items().open_store(WHO, store));
            lot.app.update();
            lot.items().store_open_to(WHO) == Some(store)
        };
        assert!(open(&mut lot), "{id}: open behind it");
        assert_eq!(lot.said::<CargoOpened>(), [CargoOpened { vehicle }], "{id}");
        assert!(lot.cargo(vehicle).open);
        // A step back it stays; past the reach, it shuts.
        lot.stand(behind + Vec3::Z * 0.3);
        lot.app.update();
        assert_eq!(lot.items().store_open_to(WHO), Some(store), "{id}");
        lot.stand(behind + Vec3::Z * 1.5);
        lot.app.update();
        assert_eq!(lot.items().store_open_to(WHO), None, "{id}: walked off");
        assert_eq!(lot.items().take_shut_on(WHO), [TOO_FAR], "{id}");
        assert_eq!(lot.said::<CargoClosed>(), [CargoClosed { vehicle }], "{id}");
        assert!(lot.items().take_shut_on(WHO).is_empty(), "said once");
        // The vehicle moves off at more than a walk.
        lot.stand(behind);
        assert!(open(&mut lot));
        let go = |lot: &mut Lot, speed: f32| {
            lot.app
                .world_mut()
                .entity_mut(vehicle)
                .insert(LinearVelocity(Vec3::NEG_Z * speed));
            lot.app.update();
            lot.items().store_open_to(WHO)
        };
        assert_eq!(go(&mut lot, 1.3), Some(store), "{id} at 4.7 km/h");
        assert_eq!(go(&mut lot, 1.5), None, "{id} at 5.4 km/h");
        assert_eq!(lot.items().take_shut_on(WHO), [MOVING], "{id}");
        go(&mut lot, 0.0);
        // Its tailgate goes the other way.
        assert!(open(&mut lot));
        lot.set_panel(vehicle, "tailgate", cargo.lies_open);
        lot.app.update();
        assert_eq!(lot.items().store_open_to(WHO), None, "{id}: tailgate shut");
        assert_eq!(lot.items().take_shut_on(WHO), ["Open the tailgate"], "{id}");
        lot.said::<CargoOpened>();
        lot.said::<CargoClosed>();
        lot.app.world_mut().entity_mut(vehicle).despawn();
        lot.app.update();
    }
}

/// A complete vehicle is made with its jack, tool roll and wheel wrench
/// in their places, each drawn at its socket; a bare one and a wreck
/// have none. The complete vehicle weighs what its definition says, and
/// what is in its bed weighs on it at the cargo's socket.
#[test]
fn a_complete_vehicle_has_its_tools() {
    let mut lot = Lot::new();
    for id in ["uaz469", "gaz66", "ural4320"] {
        let vehicle = lot.spawn(id, None);
        let def = lot.def(vehicle);
        let data = def.cargo.clone().unwrap();
        let store = store_of(vehicle);
        let kinds: Vec<String> = lot.with(|items, defs| {
            (0..3)
                .map(|place| {
                    let id = stowed_in(items, store, &data, place).unwrap();
                    defs.get(items.get(id).unwrap().def).id.clone()
                })
                .collect()
        });
        assert_eq!(kinds, [JACK, ROLL, LUG], "{id}");
        // Drawn where the sockets are, by the data's offsets.
        let models = lot.models(vehicle);
        assert_eq!(models.len(), 3, "{id}");
        let pose = VehiclePose::rest(&def);
        for (place, at) in &models {
            let wanted = stowed_at(&def, &pose, *place);
            assert!(at.translation.distance(wanted.translation) < 1e-5, "{id}");
            let (socket, _) = def.rig.cargo.stowage[*place];
            let socket = def.model.to_root(socket, |_, rest| *rest);
            let offset = Vec3::from(data.stowage[*place].offset);
            assert!(
                (socket.transform_point(offset) - at.translation).length() < 1e-5,
                "{id}: place {place}"
            );
            assert_eq!(
                offset != Vec3::ZERO,
                id == "ural4320",
                "{id}: the hull's offsets"
            );
        }
        // As it is defined: nothing on the body.
        let cargo = lot.cargo(vehicle).clone();
        assert_eq!((cargo.kg, cargo.loads.len()), (0.0, 0), "{id}");
        assert_eq!(loaded(&def, cargo.loads.iter().copied()).mass, def.mass_kg);
        // A wheel in the bed is on the body at the socket.
        let wheel = lot.with(|items, defs| {
            let filled = fill(items, defs, &def, vehicle, &[BIG_WHEEL]);
            assert!(filled.left.is_empty());
            filled.placed[0]
        });
        lot.app.update();
        let cargo = lot.cargo(vehicle).clone();
        assert_eq!(cargo.loads, [(def.rig.cargo.at, 150.0)], "{id}");
        let body = loaded(&def, cargo.loads.iter().copied());
        assert_eq!(body.mass, def.mass_kg + 150.0, "{id}");
        assert!(body.centre.z > def.centre_of_mass().z, "{id}: further back");
        assert_eq!(
            lot.said::<CargoLoaded>(),
            [CargoLoaded {
                vehicle,
                item: wheel
            }]
        );
        // A tool taken out is that much off it, and is not drawn.
        lot.said::<ToolStowed>();
        let jack = cargo.stowed[0].unwrap();
        let ground = Ground::default();
        lot.with(|items, defs| hand_over(items, defs, &ground, WHO, jack).unwrap());
        lot.app.update();
        let cargo = lot.cargo(vehicle).clone();
        assert_eq!(cargo.stowed[0], None, "{id}");
        assert_eq!(
            lot.said::<ToolStowed>(),
            [ToolStowed {
                vehicle,
                place: 0,
                stowed: false
            }],
            "{id}"
        );
        let body = loaded(&def, cargo.loads.iter().copied());
        assert!(
            (body.mass - (def.mass_kg + 150.0 - 6.0)).abs() < 1e-3,
            "{id}: {}",
            body.mass
        );
        assert_eq!(
            lot.models(vehicle)
                .iter()
                .map(|(place, _)| *place)
                .collect::<Vec<_>>(),
            [1, 2],
            "{id}: nothing is drawn in the jack's empty place"
        );
        // And put back by whoever carries it.
        lot.with(|items, defs| {
            let tool = tool_for(items, defs, WHO, &data, 0).expect("the jack is carried");
            items
                .stow(defs, tool, store, &[data.stow_compartment(0)])
                .unwrap();
        });
        lot.app.update();
        assert_eq!(lot.models(vehicle).len(), 3, "{id}");
        assert_eq!(
            lot.said::<ToolStowed>(),
            [ToolStowed {
                vehicle,
                place: 0,
                stowed: true
            }],
            "{id}"
        );
    }
    // Bare, and the wrecks: no tools, nothing drawn.
    let bare = lot.spawn("uaz469", Some(Preset::Bare));
    let mut empty = vec![bare];
    for id in ["uaz469_wreck", "gaz66_wreck", "ural4320_wreck"] {
        empty.push(lot.spawn(id, None));
    }
    for vehicle in empty {
        let def = lot.def(vehicle);
        assert_eq!(lot.cargo(vehicle).stowed, [None, None, None], "{}", def.id);
        assert!(lot.models(vehicle).is_empty(), "{}", def.id);
        assert_eq!(
            lot.items().in_store(store_of(vehicle)).count(),
            0,
            "{}",
            def.id
        );
    }
    // The bare jeep is short of its three tools' weight.
    let short: f32 = lot.cargo(bare).loads.iter().map(|(_, kg)| kg).sum();
    assert!((short + 10.5).abs() < 1e-3, "{short} kg");
}

/// A place takes its own tool and nothing else, one at a time, from the
/// window as from the selector; on the three-axle truck only while the
/// tool case's lid is open, where the open lid can be shut from the
/// tools under it.
#[test]
fn a_place_takes_its_tool_and_needs_its_lid() {
    let mut yard = Yard::new("uaz469");
    yard.items.open_store(WHO, yard.store);
    let (jack, roll, more) = (yard.lying(JACK), yard.lying(ROLL), yard.lying(JACK));
    let place = yard.place("jack");
    assert_eq!(yard.to(roll, place, 0, 0, 0), Err(Reject::WrongSlot));
    assert_eq!(yard.to(jack, place, 0, 0, 0), Ok(()));
    assert!(yard.to(more, place, 0, 0, 0).is_err(), "one jack");
    let only = [yard.data().stow_compartment(0)];
    assert_eq!(
        yard.items.stow(&yard.defs, more, yard.store, &only),
        Err(Reject::NoRoom)
    );
    // Out again by a drag, as from a pack.
    assert_eq!(yard.onto_ground(jack), Ok(()));
    assert_eq!(stowed_in(&yard.items, yard.store, yard.data(), 0), None);

    let mut lot = Lot::new();
    for id in ["ural4320", "ural4320_wreck"] {
        let vehicle = lot.spawn(id, None);
        let def = lot.def(vehicle);
        let data = def.cargo.clone().unwrap();
        let store = store_of(vehicle);
        // The wreck is given its tools as V11 would.
        if id.ends_with("wreck") {
            lot.with(|items, defs| {
                let filled = fill(items, defs, &def, vehicle, &[JACK, ROLL, LUG]);
                assert!(filled.left.is_empty());
            });
            lot.app.update();
        }
        assert!(
            lot.cargo(vehicle).stowed.iter().all(Option::is_some),
            "{id}"
        );
        let jack = lot.cargo(vehicle).stowed[0].unwrap();
        // Behind it with the cargo open: the bed is reached, the tool
        // case is not.
        lot.stand(def.rig.cargo.at.with_y(0.0) + Vec3::Z * 3.0);
        lot.set_panel(vehicle, "tailgate", !data.lies_open);
        lot.items().open_store(WHO, store);
        lot.app.update();
        assert_eq!(lot.items().store_open_to(WHO), Some(store), "{id}");
        let reach = |lot: &mut Lot| {
            let ground = Ground::default();
            lot.with(|items, defs| {
                View {
                    items,
                    defs,
                    ground: &ground,
                    holder: WHO,
                }
                .reach(jack)
            })
        };
        assert!(!reach(&mut lot), "{id}: the lid is down");
        // The selector's lines at the jack: none under the shut lid;
        // under the open one the tool, and the way to shut the lid.
        let hold = lot.hold(vehicle);
        assert_eq!(hold.places, [(true, false); 3], "{id}");
        assert!(
            lines(&def, &lot.panels(vehicle), &hold, "stow_jack").is_empty(),
            "{id}: under the shut lid"
        );
        lot.set_panel(vehicle, "toolbox_lid", true);
        lot.app.update();
        assert!(reach(&mut lot), "{id}: the lid is up");
        let panels = lot.panels(vehicle);
        let lid = def.panel("toolbox_lid").unwrap();
        let open = lines(&def, &panels, &hold, "stow_jack");
        assert_eq!(open[0].deed, Deed::Unstow(0), "{id}");
        assert_eq!(open[0].verb, "Take jack", "{id}");
        let close = open
            .iter()
            .find(|line| line.deed == Deed::Toggle(lid))
            .unwrap_or_else(|| panic!("{id}: no way to shut the lid from the jack"));
        assert!(close.verb.starts_with("Close"), "{id}: {}", close.verb);
        // Taken, the place is offered to whoever carries a jack.
        let ground = Ground::default();
        lot.with(|items, defs| hand_over(items, defs, &ground, WHO, jack).unwrap());
        let hold = lot.hold(vehicle);
        assert_eq!(hold.places[0], (false, true), "{id}");
        let open = lines(&def, &panels, &hold, "stow_jack");
        assert_eq!(
            (open[0].deed, open[0].verb.as_str()),
            (Deed::Stow(0), "Stow jack")
        );
        // With no jack carried and none there, nothing.
        lot.with(|items, defs| {
            let carried = tool_for(items, defs, WHO, &data, 0).unwrap();
            items.take(carried);
        });
        let hold = lot.hold(vehicle);
        assert!(lines(&def, &panels, &hold, "stow_jack").is_empty(), "{id}");
        lot.items().close_store(WHO, None);
    }
}

/// A wheel is changed with the jack and the wheel wrench from the
/// vehicle's own places and nothing in the pockets or the pack; without
/// them the work is refused by the tool's name as before.
#[test]
fn a_wheel_is_changed_with_the_vehicles_own_tools() {
    let mut lot = Lot::new();
    let vehicle = lot.spawn("uaz469", None);
    let def = lot.def(vehicle);
    let mut parts = Parts::new(&def, &Preset::Complete);
    let slot = def.fittings.as_ref().unwrap().slot("wheel_fl").unwrap();
    let ground = Ground::default();
    let jack = lot.cargo(vehicle).stowed[0].unwrap();
    lot.with(|items, defs| {
        // Nothing is carried.
        assert!(!items.iter().any(|item| items.carried(item.id, WHO)));
        // Without the vehicle's tools: refused by name.
        let bare = Handy {
            items,
            defs,
            holder: WHO,
            near: &[],
            waived: false,
        };
        assert_eq!(
            jack_offers(&def, &parts, &bare, 0, true)[0].2.as_deref(),
            Some("Needs a jack")
        );
        let near: Vec<ItemId> = in_vehicle(items, vehicle).collect();
        assert_eq!(near.len(), 3);
        let hand = Handy {
            near: &near,
            ..bare
        };
        assert_eq!(hand.tool(JACK), Some(jack));
        assert_eq!(jack_offers(&def, &parts, &hand, 0, true)[0].2, None);
        let run = |items: &mut Items, parts: &mut Parts, job: Job| {
            let mut events = Vec::new();
            loop {
                let mut bench = Bench {
                    def: &def,
                    parts: &mut *parts,
                    items: &mut *items,
                    defs,
                    ground: &ground,
                    holder: WHO,
                    near: &near,
                    waived: false,
                    engine: (false, 20.0),
                };
                if advance(&mut bench, job, 0.0, 0.5, &mut events)
                    .unwrap()
                    .done
                {
                    return events;
                }
            }
        };
        let up = run(items, &mut parts, Job::Jack { wheel: 0, up: true });
        assert_eq!(up, [Event::JackRaised(0)]);
        assert!(items.get(jack).is_none(), "the jack is under the jeep");
        // The wheel wrench is still in its place, and is what the wheel
        // comes off with.
        let hand = Handy {
            items,
            defs,
            holder: WHO,
            near: &near,
            waived: false,
        };
        let line = slot_offers(&def, &parts, &hand, slot);
        assert_eq!(
            (line[0].1.as_str(), &line[0].2),
            ("Remove front left wheel", &None)
        );
        let mut work = Bench {
            def: &def,
            parts: &mut parts,
            items: &mut *items,
            defs,
            ground: &ground,
            holder: WHO,
            near: &near,
            waived: false,
            engine: (false, 20.0),
        };
        assert!(remove(&mut work, slot).is_ok());
        assert!(
            work.items.in_hands(WHO).is_some(),
            "the wheel is in the hands"
        );
        assert_eq!(
            fit(&mut work, slot),
            Ok(vec![Event::Fitted(slot), Event::WheelOnHub(0)])
        );
        let down = run(
            items,
            &mut parts,
            Job::Jack {
                wheel: 0,
                up: false,
            },
        );
        assert_eq!(down, [Event::JackLowered(0)]);
        assert_eq!(items.in_hands(WHO), Some(jack), "handed back");
        // Without the wrench in its place a wheel says what it needs.
        let data = def.cargo.as_ref().unwrap();
        items.empty_store(store_of(vehicle), Some(data.stow_compartment(2)));
        let near: Vec<ItemId> = in_vehicle(items, vehicle).collect();
        parts.jack = Some(crate::vehicle::parts::Jacked {
            wheel: 0,
            raised: 1.0,
            instance: None,
        });
        let hand = Handy {
            items,
            defs,
            holder: WHO,
            near: &near,
            waived: false,
        };
        assert_eq!(
            slot_offers(&def, &parts, &hand, slot)[0].2.as_deref(),
            Some("Needs a wheel wrench")
        );
    });
}

/// A vehicle that is removed takes its store with it: every instance in
/// its bed and its places is gone, nothing lies in the world for it, and
/// what was open is shut.
#[test]
fn a_vehicle_removed_drops_and_leaks_nothing() {
    let mut lot = Lot::new();
    let before = lot.items().len();
    let vehicle = lot.spawn("gaz66", None);
    let def = lot.def(vehicle);
    lot.with(|items, defs| {
        // Wheels, a battery, a can; a pack with something in it; a rifle
        // with its parts.
        let list = [
            "VEH_PART_WHEEL_GAZ66",
            "VEH_PART_BATTERY_HEAVY",
            "VEH_FLUID_JERRYCAN",
        ];
        assert!(fill(items, defs, &def, vehicle, &list).left.is_empty());
        let first = |wanted: &dyn Fn(&crate::inventory::defs::ItemDef) -> bool| {
            defs.iter()
                .find(|(_, def)| wanted(def))
                .map(|(_, def)| def.id.clone())
                .unwrap()
        };
        let pack = first(&|def| def.is_pack());
        let rifle = first(&|def| def.weapon.is_some());
        let filled = fill(items, defs, &def, vehicle, &[&pack, &rifle]);
        assert!(filled.left.is_empty(), "{:?}", filled.left);
        let inside = items.create(
            defs,
            defs.find("VEH_PART_PLUG_SPARK").unwrap(),
            0,
            Location::Cell(
                Grid::Pack {
                    item: filled.placed[0],
                    compartment: 0,
                },
                0,
                0,
            ),
        );
        assert_eq!(items.stored(inside), Some((store_of(vehicle), 0)));
    });
    lot.items().open_store(WHO, store_of(vehicle));
    lot.app.update();
    let held = lot.items().len() - before;
    assert!(held >= 9, "{held} instances aboard");
    lot.app.world_mut().entity_mut(vehicle).despawn();
    lot.app.update();
    assert_eq!(lot.items().len(), before, "none left behind");
    assert!(lot.items().store(store_of(vehicle)).is_none());
    assert_eq!(lot.items().store_open_to(WHO), None);
    assert!(lot.items().drops.is_empty() && lot.items().placed.is_empty());
    assert!(
        lot.items().iter().all(|item| item.loc != Location::World),
        "nothing lies in the world"
    );
}

/// What V11 calls: a list of items into a wreck's cargo, a tool to its
/// own place first, and what did not go in handed back by name.
#[test]
fn a_wreck_is_filled_from_a_list() {
    let mut lot = Lot::new();
    let wreck = lot.spawn("uaz469_wreck", None);
    let def = lot.def(wreck);
    let list = [
        JACK,
        JACK,
        BIG_WHEEL,
        BIG_WHEEL,
        BIG_WHEEL,
        BIG_WHEEL,
        "NO_SUCH_ITEM",
    ];
    let filled = lot.with(|items, defs| fill(items, defs, &def, wreck, &list));
    // The second jack is in the bed, so the fourth wheel is too heavy.
    assert_eq!(filled.placed.len(), 5);
    assert_eq!(filled.left, [BIG_WHEEL, "NO_SUCH_ITEM"]);
    lot.app.update();
    let cargo = lot.cargo(wreck).clone();
    assert_eq!(
        cargo.stowed[0],
        Some(filled.placed[0]),
        "the first jack in its place"
    );
    assert_eq!(
        lot.items().stored(filled.placed[1]),
        Some((store_of(wreck), 0))
    );
    assert!((cargo.kg - 456.0).abs() < 1e-3, "{} kg", cargo.kg);
    assert_eq!(lot.models(wreck).len(), 1, "the stowed jack is drawn");
}

/// The debug page's fill reaches a chosen weight where the items can,
/// its tool boxes put a tool in and take it away, and its dead weight is
/// on the body with the items.
#[test]
fn the_debug_page_fills_and_empties() {
    let mut lot = Lot::new();
    let vehicle = lot.spawn("uaz469", None);
    let def = lot.def(vehicle);
    for kg in [100.0, 300.0, 600.0] {
        let reached = lot.with(|items, defs| {
            items.empty_store(store_of(vehicle), Some(0));
            debug::fill_to(items, defs, &def, vehicle, kg)
        });
        println!("jeep filled to {kg} kg: {reached:.1} kg");
        assert!(
            reached <= kg + 1e-3 && reached > kg - 2.0,
            "{reached} of {kg}"
        );
    }
    lot.with(|items, defs| {
        debug::set_tool(items, defs, &def, vehicle, 1, false);
        debug::set_tool(items, defs, &def, vehicle, 1, false);
    });
    lot.app.update();
    assert_eq!(lot.cargo(vehicle).stowed[1], None);
    lot.with(|items, defs| debug::set_tool(items, defs, &def, vehicle, 1, true));
    lot.app.update();
    assert!(lot.cargo(vehicle).stowed[1].is_some());
    lot.app
        .world_mut()
        .entity_mut(vehicle)
        .insert(Ballast(250.0));
    lot.app.update();
    let cargo = lot.cargo(vehicle).clone();
    let on_body: f32 = cargo.loads.iter().map(|(_, kg)| kg).sum();
    assert!((on_body - cargo.kg - 250.0).abs() < 1e-3, "{on_body}");
}

/// What the trucks' beds can be filled to with the heaviest things
/// there are: the three-axle truck's payload is more than any set of
/// items weighs in its cells (decision 0059).
#[test]
fn what_the_heaviest_items_fill_a_bed_to() {
    for (id, payload) in [("uaz469", 600.0), ("gaz66", 2000.0), ("ural4320", 5000.0)] {
        let mut lot = Lot::new();
        let vehicle = lot.spawn(id, None);
        let def = lot.def(vehicle);
        let reached = lot.with(|items, defs| debug::fill_to(items, defs, &def, vehicle, payload));
        println!("{id}: filled to {reached:.1} of {payload:.0} kg");
        assert!(reached <= payload + 1e-3, "{id}");
        if id != "ural4320" {
            assert!(reached > payload - 2.0, "{id}: {reached}");
        }
    }
}
