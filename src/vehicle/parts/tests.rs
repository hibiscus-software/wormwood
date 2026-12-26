/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The parts of the jeep as its data file and the item definitions have
//! them.

use super::{
    work::{
        Bench, Event, advance, fill_offers, fit, jack_offers, pour, remove, siphon, slot_offers,
    },
    *,
};
use crate::{
    inventory::{
        defs::Fluid,
        instance::{Contents, Holder, ItemId},
        storage::{Grid, Ground},
    },
    vehicle::{
        definition::parts::{Reservoir, Role},
        tests::jeep_def,
    },
};

const WHO: Holder = Holder(0);
const WRENCHES: &str = "VEH_TOOL_WRENCH_SET";
const LUG: &str = "VEH_TOOL_LUG_WRENCH";
const JACK: &str = "VEH_TOOL_JACK";
const HOSE: &str = "VEH_TOOL_SIPHON_HOSE";
const BATTERY: &str = "VEH_PART_BATTERY_LIGHT";
const WHEEL: &str = "VEH_PART_WHEEL_UAZ469";
const CAN: &str = "VEH_FLUID_JERRYCAN";

/// A jeep's parts and somebody's inventory beside it.
struct Yard {
    def: &'static VehicleDef,
    parts: Parts,
    items: Items,
    defs: ItemDefs,
    ground: Ground,
    near: Vec<ItemId>,
}

impl Yard {
    fn new(preset: Preset) -> Self {
        let def = jeep_def();
        Self {
            def,
            parts: Parts::new(def, &preset),
            items: Items::default(),
            defs: ItemDefs::from_repository(),
            ground: Ground::default(),
            near: Vec::new(),
        }
    }

    fn make(&mut self, id: &str, loc: Location) -> ItemId {
        let def = self.defs.find(id).unwrap();
        self.items.create(&self.defs, def, 0, loc)
    }

    fn pocket(&mut self, id: &str) -> ItemId {
        self.make(id, Location::Cell(Grid::Pocket(WHO, 0), 0, 0))
    }

    fn hands(&mut self, id: &str) -> ItemId {
        self.make(id, Location::Hands(WHO))
    }

    /// Lying within reach of the tools.
    fn lying(&mut self, id: &str) -> ItemId {
        let made = self.make(id, Location::World);
        self.near.push(made);
        made
    }

    fn slot(&self, id: &str) -> usize {
        self.def.fittings.as_ref().unwrap().slot(id).unwrap()
    }

    fn hand(&self) -> Handy<'_> {
        Handy {
            items: &self.items,
            defs: &self.defs,
            holder: WHO,
            near: &self.near,
            waived: false,
        }
    }

    fn bench(&mut self) -> Bench<'_> {
        Bench {
            def: self.def,
            parts: &mut self.parts,
            items: &mut self.items,
            defs: &self.defs,
            ground: &self.ground,
            holder: WHO,
            near: &self.near,
            waived: false,
            engine: (false, 20.0),
        }
    }

    /// The one line a slot offers: its verb and why it is refused.
    fn line(&self, slot: &str) -> (String, Option<String>) {
        let mut lines = slot_offers(self.def, &self.parts, &self.hand(), self.slot(slot));
        assert_eq!(lines.len(), 1);
        let (_, verb, blocked) = lines.remove(0);
        (verb, blocked)
    }

    fn state(&self) -> PartsState {
        PartsState::of(self.def, &self.parts, 20.0)
    }
}

/// A slot takes what its data says fits it and nothing else, and only
/// with its tools to hand.
#[test]
fn a_slot_takes_what_fits_it() {
    let mut yard = Yard::new(Preset::Bare);
    assert_eq!(
        yard.line("battery"),
        (
            "Fit battery".to_owned(),
            Some("No battery to fit".to_owned())
        )
    );
    // The truck's battery is no fit for the jeep.
    let heavy = yard.hands("VEH_PART_BATTERY_HEAVY");
    assert_eq!(yard.line("battery").1.as_deref(), Some("No battery to fit"));
    yard.items.take(heavy);
    yard.hands(BATTERY);
    assert_eq!(
        yard.line("battery").1.as_deref(),
        Some("Needs a wrench set")
    );
    // A wheel is no battery either.
    assert_eq!(
        yard.line("radiator").1.as_deref(),
        Some("No radiator to fit")
    );
    yard.pocket(WRENCHES);
    assert_eq!(yard.line("battery"), ("Fit battery".to_owned(), None));
    // Plugs are fitted out of the pocket.
    yard.pocket("VEH_PART_PLUG_SPARK");
    assert_eq!(yard.line("plugs"), ("Fit spark plugs".to_owned(), None));
}

/// A tool is looked for in the pockets and pack, then in the hands, then
/// on the ground near by; one lying farther off is not to hand.
#[test]
fn tools_are_looked_for_in_order() {
    let mut yard = Yard::new(Preset::Complete);
    assert_eq!(yard.hand().tool(JACK), None);
    let far = yard.make(JACK, Location::World);
    assert_eq!(yard.hand().tool(JACK), None, "out of reach");
    let lying = yard.lying(JACK);
    assert_eq!(yard.hand().tool(JACK), Some(lying));
    let held = yard.hands(JACK);
    assert_eq!(yard.hand().tool(JACK), Some(held));
    let stowed = yard.pocket(JACK);
    assert_eq!(yard.hand().tool(JACK), Some(stowed));
    assert_ne!(far, lying);
    // Everything a job needs, or the first thing missing.
    let needed = [WRENCHES.to_owned(), LUG.to_owned()];
    assert_eq!(
        yard.hand().lacking(&needed).as_deref(),
        Some("Needs a wrench set")
    );
    yard.lying(WRENCHES);
    assert_eq!(
        yard.hand().lacking(&needed).as_deref(),
        Some("Needs a wheel wrench")
    );
    yard.pocket(LUG);
    assert_eq!(yard.hand().lacking(&needed), None);
    // The panel's override asks for none.
    let waived = Handy {
        near: &[],
        waived: true,
        ..yard.hand()
    };
    assert_eq!(waived.lacking(&[HOSE.to_owned()]), None);
}

/// A part goes into its slot as the instance it is and comes out the
/// same one, with the state it has by then.
#[test]
fn fitting_and_removing_keep_the_instance() {
    let mut yard = Yard::new(Preset::Bare);
    yard.pocket(WRENCHES);
    let battery = yard.hands(BATTERY);
    yard.items.set_power(battery, 0.37);
    yard.items.set_condition(battery, 64.0);
    let slot = yard.slot("battery");
    let count = yard.items.len();
    assert_eq!(fit(&mut yard.bench(), slot), Ok(vec![Event::Fitted(slot)]));
    assert!(yard.items.get(battery).is_none(), "it is in the jeep now");
    assert_eq!(yard.items.len(), count - 1);
    assert_eq!(yard.items.in_hands(WHO), None);
    assert_eq!(yard.parts.charge, 0.37);
    assert_eq!(yard.state().battery, Some(0.37));
    assert_eq!(yard.state().condition[slot], Some(64.0));
    // The engine charges it and wear takes its toll meanwhile.
    yard.parts.charge = 0.8;
    yard.parts.slots[slot].as_mut().unwrap().condition = 51.0;
    assert_eq!(
        remove(&mut yard.bench(), slot),
        Ok(vec![Event::Removed(slot)])
    );
    assert_eq!(yard.items.len(), count);
    assert_eq!(yard.items.in_hands(WHO), Some(battery), "the same one");
    let back = yard.items.get(battery).unwrap();
    assert_eq!((back.power, back.condition), (Some(0.8), 51.0));
    assert_eq!(yard.state().battery, None);
    // A part the jeep was made with becomes an instance when it comes
    // off: with the hands full it is refused, and nothing is made.
    let mut yard = Yard::new(Preset::Complete);
    yard.pocket(WRENCHES);
    let slot = yard.slot("radiator");
    yard.hands(BATTERY);
    assert_eq!(yard.line("radiator").1.as_deref(), Some("Hands full"));
    let count = yard.items.len();
    assert_eq!(
        remove(&mut yard.bench(), slot),
        Err("Hands full".to_owned())
    );
    assert_eq!(yard.items.len(), count);
    assert!(yard.parts.slots[slot].is_some());
    // Plugs go to a pocket, whatever the hands hold.
    let plugs = yard.slot("plugs");
    assert!(remove(&mut yard.bench(), plugs).is_ok());
    let pocketed = yard
        .items
        .iter()
        .find(|item| yard.defs.get(item.def).id == "VEH_PART_PLUG_SPARK")
        .unwrap();
    assert!(matches!(pocketed.loc, Location::Cell(..)));
    assert!(!yard.state().plugs);
    // An undrained radiator spills.
    let held = yard.items.in_hands(WHO).unwrap();
    yard.items.take(held);
    assert!(remove(&mut yard.bench(), slot).is_ok());
    assert_eq!(yard.parts.coolant, 0.0);
    assert!(!yard.state().radiator);
}

/// A road wheel comes off only with its corner on the jack, the jack
/// goes under only a jeep that cannot roll, and it stays under a corner
/// that has no wheel.
#[test]
fn a_wheel_needs_the_jack() {
    let mut yard = Yard::new(Preset::Complete);
    yard.pocket(LUG);
    let slot = yard.slot("wheel_fl");
    assert_eq!(yard.line("wheel_fl").1.as_deref(), Some("Jack it up first"));
    let jack = |yard: &Yard, held: bool| jack_offers(yard.def, &yard.parts, &yard.hand(), 0, held);
    assert_eq!(jack(&yard, true)[0].2.as_deref(), Some("Needs a jack"));
    let tool = yard.lying(JACK);
    assert_eq!(
        jack(&yard, false)[0].2.as_deref(),
        Some("Set the handbrake")
    );
    assert_eq!(jack(&yard, true)[0].1, "Place jack");
    assert_eq!(jack(&yard, true)[0].2, None);
    // Wound up over its three seconds.
    let up = Job::Jack { wheel: 0, up: true };
    let mut events = Vec::new();
    let mut steps = 0;
    loop {
        steps += 1;
        let step = advance(&mut yard.bench(), up, 0.0, 0.1, &mut events).unwrap();
        if step.done {
            break;
        }
        assert!(steps < 100);
    }
    assert_eq!(steps, 30);
    assert_eq!(events, [Event::JackRaised(0)]);
    assert!(yard.items.get(tool).is_none(), "the jack is under the jeep");
    assert_eq!(yard.state().jacked, Some((0, 1.0)));
    // Another corner has to wait.
    let other = jack_offers(yard.def, &yard.parts, &yard.hand(), 1, true);
    assert!(other[0].2.is_some());
    assert_eq!(yard.line("wheel_fr").1.as_deref(), Some("Jack it up first"));
    // Off comes the wheel, into the hands.
    assert_eq!(
        yard.line("wheel_fl"),
        ("Remove front left wheel".to_owned(), None)
    );
    assert!(remove(&mut yard.bench(), slot).is_ok());
    assert_eq!(yard.state().wheels, [false, true, true, true]);
    let wheel = yard.items.in_hands(WHO).unwrap();
    assert_eq!(yard.defs.get(yard.items.get(wheel).unwrap().def).id, WHEEL);
    let lines = jack(&yard, true);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].2.as_deref(), Some("No wheel on the hub"));
    // Back on, the jack comes down and out, and is handed back.
    assert_eq!(
        fit(&mut yard.bench(), slot),
        Ok(vec![Event::Fitted(slot), Event::WheelOnHub(0)])
    );
    let down = Job::Jack {
        wheel: 0,
        up: false,
    };
    let mut events = Vec::new();
    while !advance(&mut yard.bench(), down, 0.0, 0.5, &mut events)
        .unwrap()
        .done
    {}
    assert_eq!(events, [Event::JackLowered(0)]);
    assert_eq!(yard.state().jacked, None);
    assert_eq!(yard.items.in_hands(WHO), Some(tool), "the same jack");
}

/// A can holds one fluid at a time up to its size, and weighs what is
/// in it.
#[test]
fn a_can_holds_one_fluid_and_weighs_it() {
    let mut yard = Yard::new(Preset::Complete);
    let can = yard.hands(CAN);
    let weight = |yard: &Yard| yard.items.loaded_weight(&yard.defs, can);
    assert_eq!(weight(&yard), 4.5);
    let fill = |fluid, litres| Some(Contents { fluid, litres });
    assert!(
        yard.items
            .set_contents(&yard.defs, can, fill(Fluid::Petrol, 20.0))
    );
    assert!((weight(&yard) - (4.5 + 20.0 * 0.74)).abs() < 1e-4);
    assert!(
        yard.items
            .set_contents(&yard.defs, can, fill(Fluid::Water, 12.5))
    );
    assert!((weight(&yard) - 17.0).abs() < 1e-4);
    assert!(
        !yard
            .items
            .set_contents(&yard.defs, can, fill(Fluid::Oil, 1.0))
    );
    assert!(
        !yard
            .items
            .set_contents(&yard.defs, can, fill(Fluid::Water, 20.5))
    );
    assert_eq!(
        yard.items.get(can).unwrap().contents,
        fill(Fluid::Water, 12.5)
    );
    // No litres is an empty can.
    assert!(
        yard.items
            .set_contents(&yard.defs, can, fill(Fluid::Water, 0.0))
    );
    assert_eq!(yard.items.get(can).unwrap().contents, None);
    // What is carried counts toward the load with what is in it.
    yard.items
        .set_contents(&yard.defs, can, fill(Fluid::Petrol, 10.0));
    assert!((yard.items.carried_weight(&yard.defs, WHO) - 11.9).abs() < 1e-4);
    // Nothing but a can is filled.
    let wheel = yard.lying(WHEEL);
    assert!(
        !yard
            .items
            .set_contents(&yard.defs, wheel, fill(Fluid::Water, 1.0))
    );
}

/// Pouring moves litres at the data's rate, and stops when the can is
/// empty or the tank full; the wrong fluid is refused.
#[test]
fn pouring_stops_at_full_and_at_empty() {
    let mut yard = Yard::new(Preset::Bare);
    let left = Reservoir::Fuel(0);
    let lines = |yard: &Yard, into| fill_offers(yard.def, &yard.parts, &yard.hand(), into);
    assert!(lines(&yard, left).is_empty(), "nothing to pour from");
    let can = yard.hands(CAN);
    assert_eq!(
        lines(&yard, left)[0].2.as_deref(),
        Some("Jerrycan is empty")
    );
    let fill = |fluid, litres| Some(Contents { fluid, litres });
    yard.items
        .set_contents(&yard.defs, can, fill(Fluid::Water, 20.0));
    assert_eq!(lines(&yard, left)[0].2.as_deref(), Some("Wrong fluid"));
    assert_eq!(
        pour(&mut yard.bench(), left, 0.1),
        Err("Wrong fluid".to_owned())
    );
    assert_eq!(yard.parts.fuel, [0.0, 0.0]);
    // Water has nowhere to go without a radiator.
    assert!(lines(&yard, Reservoir::Coolant).is_empty());
    yard.items
        .set_contents(&yard.defs, can, fill(Fluid::Petrol, 20.0));
    assert_eq!(lines(&yard, left)[0].1, "Pour petrol");
    assert_eq!(lines(&yard, left)[0].2, None);
    // A litre a second: 12.4 L are left after 7.6 s.
    for _ in 0..76 {
        assert!(!pour(&mut yard.bench(), left, 0.1).unwrap().done);
    }
    let step = pour(&mut yard.bench(), left, 0.0).unwrap();
    assert_eq!(step.text, "Jerrycan 12.4 L, Tank 7.6 / 39 L");
    // The can runs out first.
    let mut steps = 0;
    while !pour(&mut yard.bench(), left, 0.1).unwrap().done {
        steps += 1;
        assert!(steps < 1000);
    }
    assert!((yard.parts.fuel[0] - 20.0).abs() < 1e-3);
    assert_eq!(yard.items.get(can).unwrap().contents, None);
    assert_eq!(
        lines(&yard, left)[0].2.as_deref(),
        Some("Jerrycan is empty")
    );
    // A nearly full tank takes only what it has room for.
    yard.parts.fuel[0] = 38.0;
    yard.items
        .set_contents(&yard.defs, can, fill(Fluid::Petrol, 20.0));
    while !pour(&mut yard.bench(), left, 0.1).unwrap().done {}
    assert!((yard.parts.fuel[0] - 39.0).abs() < 1e-3);
    let in_can = yard.items.get(can).unwrap().contents.unwrap().litres;
    assert!((in_can - 19.0).abs() < 1e-3, "nothing is lost: {in_can}");
    assert_eq!(lines(&yard, left)[0].2.as_deref(), Some("Tank is full"));
    // Out again through the hose, half as fast, until the can is full.
    assert_eq!(lines(&yard, left)[1].1, "Siphon petrol");
    assert_eq!(
        lines(&yard, left)[1].2.as_deref(),
        Some("Needs a siphon hose")
    );
    yard.pocket(HOSE);
    assert!(!siphon(&mut yard.bench(), 0, 1.0).unwrap().done);
    assert!((yard.parts.fuel[0] - 38.5).abs() < 1e-3);
    assert!(siphon(&mut yard.bench(), 0, 1.0).unwrap().done);
    assert!((yard.parts.fuel[0] - 38.0).abs() < 1e-3);
    assert_eq!(lines(&yard, left)[1].2.as_deref(), Some("Jerrycan is full"));
    // Oil comes out of the oil can, into the engine and nowhere else.
    yard.items.take(can);
    let oil = yard.hands("VEH_FLUID_OIL_CAN");
    yard.items
        .set_contents(&yard.defs, oil, fill(Fluid::Oil, 5.0));
    assert_eq!(lines(&yard, left)[0].2.as_deref(), Some("Wrong fluid"));
    assert_eq!(lines(&yard, Reservoir::Oil)[0].2, None);
    while !pour(&mut yard.bench(), Reservoir::Oil, 0.5).unwrap().done {}
    assert!((yard.parts.oil - 5.0).abs() < 1e-3);
}

/// The presets: everything, nothing, and what is asked for.
#[test]
fn presets_make_the_jeep() {
    let def = jeep_def();
    let fittings = def.fittings.as_ref().unwrap();
    assert_eq!(fittings.slots.len(), 8);
    let complete = Parts::new(def, &Preset::Complete);
    assert!(complete.slots.iter().all(Option::is_some));
    assert_eq!(complete.fuel, [39.0, 39.0]);
    assert_eq!(
        (complete.coolant, complete.oil, complete.charge),
        (13.0, 5.8, 1.0)
    );
    // Complete is the jeep as it is defined: it adds no load.
    assert!(part_loads(def, &complete).is_empty());
    let bare = Parts::new(def, &Preset::Bare);
    let there: Vec<&str> = fittings
        .slots
        .iter()
        .zip(&bare.slots)
        .filter(|(_, fit)| fit.is_some())
        .map(|(slot, _)| slot.id.as_str())
        .collect();
    assert_eq!(there, ["wheel_fr", "wheel_rl", "spare"]);
    assert_eq!(bare.fuel, [0.0, 0.0]);
    assert_eq!((bare.coolant, bare.oil, bare.charge), (0.0, 0.0, 0.0));
    // Bare it is lighter by its parts and what was in it.
    let lighter: f32 = part_loads(def, &bare).iter().map(|(_, kg)| kg).sum();
    let parts = 19.0 + 9.0 + 0.3 + 2.0 * 32.0;
    let fluids = 78.0 * 0.74 + 13.0 + 5.8 * 0.88;
    assert!((lighter + parts + fluids).abs() < 0.3, "{lighter}");
    let custom = Parts::new(
        def,
        &Preset::Custom(Loadout {
            fitted: vec!["battery".to_owned(), "wheel_rl".to_owned()],
            fuel: [5.0, 100.0],
            coolant: 4.0,
            oil: 1.0,
            charge: 0.5,
        }),
    );
    let state = PartsState::of(def, &custom, 20.0);
    assert_eq!(state.battery, Some(0.5));
    assert_eq!(state.wheels, [false, false, true, false]);
    assert!(!state.spare && !state.plugs && !state.radiator);
    assert_eq!(state.fuel, [5.0, 39.0], "no more than a tank holds");
    assert_eq!(state.coolant, 0.0, "no radiator holds no coolant");
    assert!(state.oil_low);
}

/// What the engine starts on is the parts' state.
#[test]
fn the_parts_decide_whether_it_starts() {
    let def = jeep_def();
    let fittings = def.fittings.as_ref().unwrap();
    let state = |parts: &Parts| PartsState::of(def, parts, 20.0);
    let complete = Parts::new(def, &Preset::Complete);
    let whole = state(&complete);
    assert!(whole.live() && whole.sparks() && whole.starter() == 1.0);
    assert!(!whole.overheating && !whole.oil_low);
    assert_eq!((whole.coolant, whole.oil), (1.0, 1.0));
    // No battery: nothing electric at all.
    let mut parts = complete.clone();
    parts.set(fittings.role(Role::Battery).unwrap(), false);
    let dead = state(&parts);
    assert!(!dead.live() && !dead.sparks() && dead.starter() == 0.0);
    // A flat one is no better; a weak one turns the starter slowly.
    let mut parts = complete.clone();
    parts.charge = 0.0;
    assert!(!state(&parts).live() && state(&parts).starter() == 0.0);
    parts.charge = 0.45;
    let weak = state(&parts);
    assert!(weak.sparks() && weak.starter() > 0.0 && weak.starter() < 1.0);
    assert!(weak.engine.starter_speed < 0.9 && !weak.engine.clicks);
    // A weaker one only clicks its solenoid.
    parts.charge = 0.3;
    let weaker = state(&parts);
    assert!(weaker.sparks() && weaker.starter() == 0.0 && weaker.engine.clicks);
    // No plugs: it cranks and never catches.
    let mut parts = complete.clone();
    parts.set(fittings.role(Role::Plugs).unwrap(), false);
    let plugless = state(&parts);
    assert!(plugless.live() && plugless.starter() == 1.0 && !plugless.sparks());
    // Oil below a quarter lights the lamp; hot coolant is overheating.
    let mut parts = complete.clone();
    parts.oil = 0.26 * fittings.fluids.oil_l;
    assert!(!state(&parts).oil_low);
    parts.oil = 0.24 * fittings.fluids.oil_l;
    assert!(state(&parts).oil_low);
    assert!(PartsState::of(def, &complete, fittings.fluids.overheat_c + 1.0).overheating);
    // A vehicle with no fittings has everything built in.
    let wreck = crate::vehicle::tests::wreck_def();
    let built_in = PartsState::of(wreck, &Parts::new(wreck, &Preset::Bare), 20.0);
    assert!(built_in.plugs && built_in.radiator && built_in.spare);
}

/// The condition panel says what is true of the jeep at each stage, in
/// its three groups.
#[test]
fn the_condition_panel_says_what_is_there() {
    use super::status::{Standing, condition};
    let def = jeep_def();
    // (group, name, value, standing)
    let read = |parts: &Parts| -> Vec<(&'static str, String, String, Standing)> {
        condition(def, parts, false)
            .into_iter()
            .flat_map(|group| {
                group
                    .lines
                    .into_iter()
                    .map(move |line| (group.title, line.name, line.value, line.standing))
            })
            .collect()
    };
    type Lines = [(&'static str, String, String, Standing)];
    let of = |lines: &Lines, group: &str, name: &str| {
        let line = lines
            .iter()
            .find(|line| line.0 == group && line.1 == name)
            .unwrap_or_else(|| panic!("no {group} / {name}"));
        (line.2.clone(), line.3)
    };
    let titles = |parts: &Parts| -> Vec<&'static str> {
        condition(def, parts, false)
            .iter()
            .map(|group| group.title)
            .collect()
    };
    // The jeep wears (handoff V7): a new part that is there is Good.
    let fitted = ("Good".to_owned(), Standing::Fitted);
    let missing = ("Missing".to_owned(), Standing::Missing);

    let complete = Parts::new(def, &Preset::Complete);
    assert_eq!(titles(&complete), ["Engine", "Fluids", "Wheels"]);
    let lines = read(&complete);
    // The engine and its three parts, four levels, four road wheels and
    // the spare.
    assert_eq!(lines.len(), 13);
    assert_eq!(of(&lines, "Engine", "Engine"), fitted);
    assert!(lines.iter().all(|line| line.3 != Standing::Missing));
    assert_eq!(of(&lines, "Engine", "Battery"), fitted);
    assert_eq!(of(&lines, "Fluids", "Oil").0, "5.8 / 5.8 L");
    assert_eq!(of(&lines, "Fluids", "Coolant").0, "13.0 / 13 L");
    assert_eq!(of(&lines, "Fluids", "Left tank").0, "39.0 / 39 L");
    assert_eq!(of(&lines, "Wheels", "Spare"), fitted);

    // The bare jeep is the guide's eleven lines and the engine's own.
    let mut parts = Parts::new(def, &Preset::Bare);
    let bare = read(&parts);
    assert_eq!(bare.len(), 12);
    for name in ["Battery", "Radiator", "Spark plugs"] {
        assert_eq!(of(&bare, "Engine", name), missing, "{name}");
    }
    for name in ["Front left", "Rear right"] {
        assert_eq!(of(&bare, "Wheels", name), missing, "{name}");
    }
    // The spare is on its bracket and says nothing of the bare hubs.
    for name in ["Front right", "Rear left", "Spare"] {
        assert_eq!(of(&bare, "Wheels", name), fitted, "{name}");
    }
    // No litres is a level, and reads differently from no part.
    for (name, value) in [
        ("Oil", "0.0 / 5.8 L"),
        ("Left tank", "0.0 / 39 L"),
        ("Right tank", "0.0 / 39 L"),
    ] {
        assert_eq!(
            of(&bare, "Fluids", name),
            (value.to_owned(), Standing::Level),
            "{name}"
        );
    }
    assert!(
        !bare.iter().any(|line| line.1 == "Coolant"),
        "no radiator, no coolant level"
    );

    // Half way through the revival.
    let fittings = def.fittings.as_ref().unwrap();
    parts.set(fittings.slot("battery").unwrap(), true);
    parts.charge = 0.62;
    parts.set(fittings.slot("radiator").unwrap(), true);
    parts.coolant = 6.5;
    parts.fuel[0] = 20.0;
    let half = read(&parts);
    assert_eq!(of(&half, "Engine", "Battery"), fitted);
    assert_eq!(of(&half, "Engine", "Radiator"), fitted);
    assert_eq!(of(&half, "Fluids", "Coolant").0, "6.5 / 13 L");
    assert_eq!(of(&half, "Fluids", "Left tank").0, "20.0 / 39 L");
    assert_eq!(of(&half, "Engine", "Spark plugs"), missing);
    // A battery that cannot turn the starter is a fault of its own.
    parts.charge = 0.05;
    let flat = read(&parts);
    assert_eq!(
        of(&flat, "Engine", "Battery"),
        ("Flat".to_owned(), Standing::Flat)
    );

    // With the spare taken off and every road wheel on, only the spare
    // is missing: a position is never read from another.
    let mut swapped = Parts::new(def, &Preset::Complete);
    swapped.set(fittings.slot("spare").unwrap(), false);
    let lines = read(&swapped);
    assert_eq!(of(&lines, "Wheels", "Spare"), missing);
    assert_eq!(of(&lines, "Wheels", "Front left"), fitted);

    // A vehicle without fittings has no panel.
    let wreck = crate::vehicle::tests::wreck_def();
    assert!(condition(wreck, &Parts::new(wreck, &Preset::Bare), false).is_empty());
}

/// What a job says when it ends.
#[test]
fn a_job_says_what_came_of_it() {
    use crate::vehicle::definition::parts::Reservoir;
    let def = jeep_def();
    let fittings = def.fittings.as_ref().unwrap();
    let battery = fittings.slot("battery").unwrap();
    let said = |job: Job, done: bool| job.ended(fittings, done);
    assert_eq!(
        said(Job::Fit(battery), true).as_deref(),
        Some("Battery fitted")
    );
    assert_eq!(
        said(Job::Remove(battery), true).as_deref(),
        Some("Battery removed")
    );
    assert_eq!(said(Job::Fit(battery), false).as_deref(), Some("Stopped"));
    let jack = |up| Job::Jack { wheel: 0, up };
    assert_eq!(said(jack(true), true).as_deref(), Some("Jack raised"));
    assert_eq!(said(jack(false), true).as_deref(), Some("Jack lowered"));
    assert_eq!(said(Job::Pour(Reservoir::Oil), true), None);
    assert_eq!(said(Job::Siphon(0), false), None);
}

use crate::vehicle::parts::work::{patch_tyre, repair_engine, repair_offers};

const ENGINE_KIT: &str = "VEH_REPAIR_ENGINE_KIT";
const PATCH: &str = "VEH_REPAIR_TIRE_PATCH";

/// Why the engine repair is refused as things are, or `None` when it is
/// offered freely; `Err` when it is not offered at all.
fn engine_repair(yard: &Yard, engine: (bool, f32)) -> Result<Option<String>, ()> {
    repair_offers(yard.def, &yard.parts, &yard.hand(), engine)
        .into_iter()
        .next()
        .map(|(_, _, blocked)| blocked)
        .ok_or(())
}

/// An engine repair kit gives a worn engine 0.35 back, up to 0.8 and no
/// further; it wants the engine stopped and cool, the wrenches and the
/// kit, in that order, and the kit is used up (handoff V7).
#[test]
fn an_engine_kit_mends_a_worn_engine_up_to_its_ceiling() {
    let mut yard = Yard::new(Preset::Complete);
    assert_eq!(
        engine_repair(&yard, (false, 20.0)),
        Err(()),
        "nothing to mend"
    );
    yard.parts.wear.engine = 0.3;
    let why = |yard: &Yard, engine| engine_repair(yard, engine).unwrap();
    assert_eq!(why(&yard, (true, 90.0)).as_deref(), Some("Stop the engine"));
    assert_eq!(
        why(&yard, (false, 90.0)).as_deref(),
        Some("Engine is too hot")
    );
    let no_tools = why(&yard, (false, 20.0)).unwrap();
    yard.pocket(WRENCHES);
    let no_kit = why(&yard, (false, 20.0)).unwrap();
    assert_ne!(no_tools, no_kit);
    assert_eq!(repair_engine(&mut yard.bench()), Err(no_kit));
    assert_eq!(yard.parts.wear.engine, 0.3);
    let kit = yard.pocket(ENGINE_KIT);
    assert_eq!(why(&yard, (false, 20.0)), None);
    // Hot or running it is refused and the kit is kept.
    let mut bench = yard.bench();
    bench.engine = (false, 90.0);
    assert!(repair_engine(&mut bench).is_err());
    assert!(yard.items.get(kit).is_some());
    assert!(repair_engine(&mut yard.bench()).is_ok());
    assert!((yard.parts.wear.engine - 0.65).abs() < 1e-6);
    assert!(yard.items.get(kit).is_none(), "the kit is used up");
    // The next one only reaches the ceiling, and at the ceiling none is
    // taken.
    yard.pocket(ENGINE_KIT);
    assert!(repair_engine(&mut yard.bench()).is_ok());
    assert!((yard.parts.wear.engine - 0.8).abs() < 1e-6);
    let spare = yard.pocket(ENGINE_KIT);
    assert_eq!(engine_repair(&yard, (false, 20.0)), Err(()));
    assert!(repair_engine(&mut yard.bench()).is_err());
    assert!(yard.items.get(spare).is_some());
    // A holed sump is mended by one, whatever the engine is like.
    yard.parts.wear.engine = 1.0;
    yard.parts.wear.oil_leak = 0.003;
    assert!(repair_engine(&mut yard.bench()).is_ok());
    assert_eq!(
        (yard.parts.wear.oil_leak, yard.parts.wear.engine),
        (0.0, 1.0)
    );
    assert!(yard.items.get(spare).is_none());
}

/// A seized engine takes two kits, and comes back at 0.35.
#[test]
fn a_seized_engine_takes_two_kits() {
    let mut yard = Yard::new(Preset::Complete);
    yard.pocket(WRENCHES);
    yard.parts.wear.seized = true;
    yard.parts.wear.engine = 0.0;
    assert!(!yard.state().engine.runs, "seized");
    yard.pocket(ENGINE_KIT);
    assert!(repair_engine(&mut yard.bench()).is_ok());
    assert!(yard.parts.wear.seized, "one kit is not enough");
    assert!(!yard.state().engine.runs);
    assert!(repair_engine(&mut yard.bench()).is_err(), "no second kit");
    yard.pocket(ENGINE_KIT);
    assert!(repair_engine(&mut yard.bench()).is_ok());
    assert!(!yard.parts.wear.seized);
    assert!((yard.parts.wear.engine - 0.35).abs() < 1e-6);
    assert!(yard.state().engine.runs);
    let status = crate::vehicle::parts::status::condition(yard.def, &yard.parts, false);
    let engine = status
        .iter()
        .flat_map(|group| &group.lines)
        .find(|line| line.name == "Engine")
        .unwrap();
    assert_eq!(engine.value, "Poor");
}

/// Winds the jack up under a wheel.
fn jack_up(yard: &mut Yard, wheel: usize) {
    yard.lying(JACK);
    let up = Job::Jack { wheel, up: true };
    let mut events = Vec::new();
    while !advance(&mut yard.bench(), up, 0.0, 0.1, &mut events)
        .unwrap()
        .done
    {}
}

/// A flat tyre is patched on its wheel with the wheel off the ground:
/// the patch kit is used up and the tyre holds air again, as worn as it
/// was. One worn past 0.2 is past patching. A wheel taken off flat is
/// still flat when it is put back (handoff V7).
#[test]
fn a_patch_kit_mends_a_flat_tyre() {
    let mut yard = Yard::new(Preset::Complete);
    let slot = yard.slot("wheel_fl");
    let patch = |yard: &Yard| {
        slot_offers(yard.def, &yard.parts, &yard.hand(), slot)
            .into_iter()
            .find(|(job, ..)| *job == Job::PatchTyre(slot))
            .map(|(_, _, blocked)| blocked)
    };
    assert_eq!(patch(&yard), None, "a tyre that holds air is not patched");
    {
        let tyre = yard.parts.slots[slot].as_mut().unwrap();
        tyre.puncture = Some(0.0);
        tyre.condition = 15.0;
    }
    assert_eq!(yard.state().tyres[0].drop, 0.06, "flat");
    assert_eq!(
        patch(&yard).unwrap().as_deref(),
        Some("Tyre is past patching")
    );
    yard.parts.slots[slot].as_mut().unwrap().condition = 60.0;
    assert_eq!(patch(&yard).unwrap().as_deref(), Some("Jack it up first"));
    jack_up(&mut yard, 0);
    let no_tool = patch(&yard).unwrap().unwrap();
    yard.pocket(LUG);
    let no_kit = patch(&yard).unwrap().unwrap();
    assert_ne!(no_tool, no_kit);
    assert_eq!(patch_tyre(&mut yard.bench(), slot), Err(no_kit));
    let kit = yard.pocket(PATCH);
    assert_eq!(patch(&yard), Some(None));
    assert!(patch_tyre(&mut yard.bench(), slot).is_ok());
    assert!(yard.items.get(kit).is_none(), "the kit is used up");
    let tyre = yard.parts.slots[slot].as_ref().unwrap();
    assert_eq!((tyre.puncture, tyre.condition), (None, 60.0));
    assert_eq!(yard.state().tyres[0].drop, 0.0);
    // Flat again, and changed: the flat goes with the wheel.
    yard.parts.slots[slot].as_mut().unwrap().puncture = Some(0.0);
    assert!(remove(&mut yard.bench(), slot).is_ok());
    let wheel = yard.items.in_hands(WHO).unwrap();
    assert_eq!(yard.items.get(wheel).unwrap().puncture, Some(0.0));
    assert!(fit(&mut yard.bench(), slot).is_ok());
    assert!(yard.parts.slots[slot].as_ref().unwrap().flat());
}

/// The trucks of handoff VT1: every slot of each gives up its part and
/// takes it back, a road wheel only on the jack; the part that comes off
/// is the one its data names, and a wheel is in the hands.
#[test]
fn every_part_of_a_truck_comes_off_and_goes_back() {
    for id in ["gaz66", "ural4320"] {
        crate::vehicle::tests::on_vehicle(id, || {
            let mut yard = Yard::new(Preset::Complete);
            yard.pocket(WRENCHES);
            yard.pocket(LUG);
            let fittings = yard.def.fittings.as_ref().unwrap();
            let whole = yard.state();
            for (slot, data) in fittings.slots.iter().enumerate() {
                let wheel = match data.role {
                    Role::Wheel(wheel) => Some(wheel),
                    _ => None,
                };
                let jack = |up| Job::Jack {
                    wheel: wheel.unwrap_or(0),
                    up,
                };
                let wind = |yard: &mut Yard, job| {
                    let mut events = Vec::new();
                    while !advance(&mut yard.bench(), job, 0.0, 0.5, &mut events)
                        .unwrap()
                        .done
                    {}
                };
                if wheel.is_some() {
                    assert_eq!(
                        yard.line(&data.id).1.as_deref(),
                        Some("Jack it up first"),
                        "{id} {}",
                        data.id
                    );
                    yard.lying(JACK);
                    wind(&mut yard, jack(true));
                }
                assert_eq!(
                    remove(&mut yard.bench(), slot),
                    Ok(vec![Event::Removed(slot)]),
                    "{id} {}",
                    data.id
                );
                assert!(yard.parts.slots[slot].is_none());
                let part = yard
                    .items
                    .iter()
                    .find(|item| yard.defs.get(item.def).id == data.fits[0].item)
                    .unwrap_or_else(|| panic!("{id}: no {} came off", data.fits[0].item))
                    .id;
                if matches!(data.role, Role::Wheel(_) | Role::Spare) {
                    assert_eq!(yard.items.in_hands(WHO), Some(part), "{id} {}", data.id);
                }
                let fitted = fit(&mut yard.bench(), slot);
                assert!(fitted.is_ok(), "{id} {}: {fitted:?}", data.id);
                assert!(yard.items.get(part).is_none(), "it is on the truck");
                if wheel.is_some() {
                    wind(&mut yard, jack(false));
                    let tool = yard.items.in_hands(WHO).unwrap();
                    yard.items.take(tool);
                    yard.near.clear();
                }
            }
            // All back: it is the truck it was, but for the coolant the
            // radiator spilt.
            let after = yard.state();
            assert_eq!(after.wheels, whole.wheels, "{id}");
            assert_eq!(
                (after.battery, after.plugs, after.radiator, after.spare),
                (whole.battery, whole.plugs, whole.radiator, whole.spare)
            );
            assert_eq!(yard.parts.coolant, 0.0);
            println!(
                "{id}: {} slots off and on again: {}",
                fittings.slots.len(),
                fittings
                    .slots
                    .iter()
                    .map(|slot| slot.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        });
    }
}

/// What each truck burns goes into its tanks and nothing else does;
/// water and oil go where they go on the jeep.
#[test]
fn a_truck_takes_its_own_fuel() {
    for (id, fuel, wrong, tanks) in [
        ("gaz66", Fluid::Petrol, Fluid::Diesel, 2),
        ("ural4320", Fluid::Diesel, Fluid::Petrol, 1),
    ] {
        crate::vehicle::tests::on_vehicle(id, || {
            let mut yard = Yard::new(Preset::Complete);
            let fittings = yard.def.fittings.as_ref().unwrap();
            let chassis = yard.def.chassis.as_ref().unwrap();
            let size = chassis.powertrain.fuel.tank_l;
            let full: f32 = yard.parts.fuel.iter().sum();
            assert!((full - size * tanks as f32).abs() < 1e-3, "{id}: {full} L");
            yard.parts.fuel = [0.0; 2];
            yard.parts.coolant = 0.0;
            yard.parts.oil = 0.0;
            let lines = |yard: &Yard, into| fill_offers(yard.def, &yard.parts, &yard.hand(), into);
            let can = yard.hands(CAN);
            let fill = |fluid, litres| Some(Contents { fluid, litres });
            yard.items.set_contents(&yard.defs, can, fill(wrong, 20.0));
            for tank in 0..tanks {
                assert_eq!(
                    lines(&yard, Reservoir::Fuel(tank))[0].2.as_deref(),
                    Some("Wrong fluid"),
                    "{id}"
                );
            }
            assert_eq!(
                pour(&mut yard.bench(), Reservoir::Fuel(0), 0.1),
                Err("Wrong fluid".to_owned())
            );
            yard.items.set_contents(&yard.defs, can, fill(fuel, 20.0));
            for tank in 0..tanks {
                assert_eq!(lines(&yard, Reservoir::Fuel(tank))[0].2, None, "{id}");
            }
            // A tank the truck does not have holds nothing and takes
            // nothing.
            if tanks < yard.parts.fuel.len() {
                assert_eq!(chassis.powertrain.tank(tanks), 0.0);
                assert!(lines(&yard, Reservoir::Fuel(tanks))[0].2.is_some(), "{id}");
            }
            while !pour(&mut yard.bench(), Reservoir::Fuel(0), 0.1)
                .unwrap()
                .done
            {}
            assert!((yard.parts.fuel[0] - 20.0).abs() < 1e-3, "{id}");
            // Water into the radiator, to what it holds.
            yard.items
                .set_contents(&yard.defs, can, fill(Fluid::Water, 20.0));
            assert_eq!(lines(&yard, Reservoir::Coolant)[0].2, None, "{id}");
            while !pour(&mut yard.bench(), Reservoir::Coolant, 0.5)
                .unwrap()
                .done
            {}
            assert!((yard.parts.coolant - 20.0).abs() < 1e-3, "{id}");
            assert!(fittings.fluids.coolant_l > 20.0 && fittings.fluids.oil_l > 5.0);
            yard.items.take(can);
            let oil = yard.hands("VEH_FLUID_OIL_CAN");
            yard.items
                .set_contents(&yard.defs, oil, fill(Fluid::Oil, 5.0));
            while !pour(&mut yard.bench(), Reservoir::Oil, 0.5).unwrap().done {}
            assert!((yard.parts.oil - 5.0).abs() < 1e-3, "{id}");
            println!(
                "{id}: {tanks} x {size} L of {fuel:?}, coolant {} L, oil {} L",
                fittings.fluids.coolant_l, fittings.fluids.oil_l
            );
        });
    }
}

/// What a truck starts on: the Ural wants both its batteries and no
/// plugs at all, the GAZ-66 its one battery and both banks' plugs; the
/// weaker of two batteries is the one the starter has.
#[test]
fn a_trucks_parts_decide_whether_it_starts() {
    for id in ["gaz66", "ural4320"] {
        crate::vehicle::tests::on_vehicle(id, || {
            let def = jeep_def();
            let fittings = def.fittings.as_ref().unwrap();
            let state = |parts: &Parts| PartsState::of(def, parts, 20.0);
            let complete = Parts::new(def, &Preset::Complete);
            let whole = state(&complete);
            assert!(
                whole.live() && whole.sparks() && whole.starter() == 1.0,
                "{id}"
            );
            let batteries: Vec<usize> = fittings.roles(Role::Battery).collect();
            let plugs: Vec<usize> = fittings.roles(Role::Plugs).collect();
            println!(
                "{id}: {} batteries, {} sets of plugs",
                batteries.len(),
                plugs.len()
            );
            // Any one battery out: nothing electric.
            for &slot in &batteries {
                let mut parts = complete.clone();
                parts.set(slot, false);
                let dead = state(&parts);
                assert!(!dead.live() && dead.starter() == 0.0, "{id}");
            }
            // Any one set of plugs out: it cranks and never catches.
            for &slot in &plugs {
                let mut parts = complete.clone();
                parts.set(slot, false);
                let plugless = state(&parts);
                assert!(plugless.live() && !plugless.sparks(), "{id}");
            }
            // A tired battery among good ones is the one that cranks.
            let tired = |slots: &[usize]| {
                let mut parts = complete.clone();
                for &slot in slots {
                    parts.slots[slot].as_mut().unwrap().condition = 30.0;
                }
                PartsState::of(def, &parts, -10.0).engine.starter_speed
            };
            let (fresh, one, all) = (tired(&[]), tired(&batteries[..1]), tired(&batteries));
            println!("{id}: the starter turns at {fresh:.2} new, {one:.2} one tired, {all:.2} all");
            assert!(one < fresh - 0.05, "{id}");
            assert!((one - all).abs() < 1e-6, "{id}: the weaker one governs");
        });
    }
    let defs = crate::vehicle::Definitions::load();
    let count = |id: &str, role| {
        let def = defs.get(defs.find(id).unwrap());
        def.fittings.as_ref().unwrap().roles(role).count()
    };
    assert_eq!(count("gaz66", Role::Battery), 1);
    assert_eq!(count("gaz66", Role::Plugs), 2);
    assert_eq!(count("ural4320", Role::Battery), 2);
    assert_eq!(count("ural4320", Role::Plugs), 0);
}
