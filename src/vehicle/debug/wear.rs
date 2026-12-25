/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Wear page of the vehicle tab (handoff V7): the scale, the clock
//! and the seed, every condition, every fluid and the coolant's
//! temperature by hand, a button for each failure, an hour of driving at
//! a click, and what wear and failure said. The tab (`panel`) says which
//! vehicle; what is drawn and what each widget does is here.

use avian3d::prelude::*;
use bevy::prelude::*;
use imgui::{TreeNodeFlags, Ui};

use super::{
    panel::fluids,
    said::{Said, Topic},
};
use crate::{
    vehicle::{
        Definitions, Drivetrain, Parts, Vehicle, VehicleDef,
        definition::parts::Role,
        wear::{
            EngineSeized, Event, ImpactTaken, LampBroken, LeakStarted, LeakStopped, Misfire,
            RepairEnded, RepairStarted, StarterClick, SteamStarted, SteamStopped, TyreFlat,
            TyrePunctured, Wear, WearClock, WearRun,
            age::{self, Day},
            step, tell,
        },
    },
    weather::WeatherState,
};

/// How many times over the clock can run.
const CLOCKS: [f32; 4] = [1.0, 10.0, 60.0, 600.0];
/// The most the wear scale's slider gives, and the step it moves in.
const SCALE_MOST: f32 = 10.0;
const SCALE_STEP: f32 = 0.5;
/// The ends of the coolant temperature's slider, degrees C.
const HEAT: (f32, f32) = (-30.0, 130.0);
/// How many lines of the log show at once.
const LOG_LINES: f32 = 8.0;

/// A failure a button makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fail {
    SlowPuncture,
    Burst,
    Radiator,
    Oil,
    Fuel,
    Overheat,
    Seize,
    Lamps,
    Plugs,
    TiredBattery,
    FlatBattery,
    Mend,
}

/// The failures that are not a wheel's, in the order of their buttons.
const FAILS: [(&str, Fail); 10] = [
    ("Radiator leak", Fail::Radiator),
    ("Oil leak", Fail::Oil),
    ("Fuel leak, left tank", Fail::Fuel),
    ("Overheat", Fail::Overheat),
    ("Seize the engine", Fail::Seize),
    ("Break the headlamps", Fail::Lamps),
    ("Foul the plugs", Fail::Plugs),
    ("Tired battery", Fail::TiredBattery),
    ("Flatten the battery", Fail::FlatBattery),
    ("Mend everything", Fail::Mend),
];

/// What a widget of the page asks of the nearest vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Ask {
    /// The definition's wear scale.
    Scale(f32),
    /// How many times over the wear's clock runs.
    Clock(f32),
    /// The chances start again from this seed.
    Seed(u64),
    /// The engine's condition, 0 to 1. One that is not lowered is freed
    /// if it had seized.
    Engine(f32),
    /// The condition of the part in this slot, 0 to 100.
    Part(usize, f32),
    /// The coolant's temperature, degrees C.
    Heat(f32),
    /// A failure; a puncture is of this wheel.
    Fail(Fail, usize),
    /// An hour of mixed roads.
    Age,
}

/// What the page keeps between frames.
#[derive(Resource, Default)]
pub(super) struct WearPanel {
    /// Which of the wheels a puncture is given to.
    wheel: usize,
    /// The seed in the field, and the vehicle it was taken from.
    seed: u64,
    seed_of: Option<Entity>,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<WearPanel>().add_systems(Update, listen);
}

/// The Wear page, for the nearest vehicle: `temperature` is its
/// coolant's and `clock` is how fast the wear's clock runs.
pub(super) fn page(
    ui: &Ui,
    commands: &mut Commands,
    state: &mut WearPanel,
    (vehicle, def): (Entity, &VehicleDef),
    parts: &mut Mut<Parts>,
    (temperature, clock): (Option<f32>, f32),
    said: &Said,
) {
    let (Some(fittings), Some(wear)) = (&def.fittings, &def.wear) else {
        ui.text_disabled("The nearest vehicle does not wear.");
        return;
    };
    let mut asks: Vec<Ask> = Vec::new();

    let mut scale = wear.wear_scale;
    if ui
        .slider_config("Wear scale", 0.0, SCALE_MOST)
        .display_format("%.1f")
        .build(&mut scale)
    {
        asks.push(Ask::Scale((scale / SCALE_STEP).round() * SCALE_STEP));
    }
    ui.text("Clock");
    for times in CLOCKS {
        ui.same_line();
        if ui.radio_button_bool(format!("x{times:.0}"), clock == times) {
            asks.push(Ask::Clock(times));
        }
    }
    if state.seed_of != Some(vehicle) {
        (state.seed, state.seed_of) = (parts.wear.seed, Some(vehicle));
    }
    ui.set_next_item_width(180.0);
    ui.input_scalar("Seed", &mut state.seed).build();
    ui.same_line();
    if ui.button("Reseed") {
        asks.push(Ask::Seed(state.seed));
    }
    ui.same_line();
    ui.text_disabled(format!("now {}", parts.wear.seed));
    if ui.button("Age it an hour of mixed roads") {
        asks.push(Ask::Age);
    }

    if ui.collapsing_header("Failures", TreeNodeFlags::DEFAULT_OPEN) {
        let wheels: Vec<(usize, &str)> = fittings
            .slots
            .iter()
            .filter_map(|slot| match slot.role {
                Role::Wheel(wheel) => Some((wheel, slot.id.as_str())),
                _ => None,
            })
            .collect();
        state.wheel = state.wheel.min(wheels.len().saturating_sub(1));
        // The front left where the fittings name no wheel.
        let wheel = wheels.get(state.wheel).map_or(0, |(wheel, _)| *wheel);
        ui.set_next_item_width(180.0);
        ui.combo("Wheel", &mut state.wheel, &wheels, |(_, id)| (*id).into());
        ui.same_line();
        if ui.button("Slow puncture") {
            asks.push(Ask::Fail(Fail::SlowPuncture, wheel));
        }
        ui.same_line();
        if ui.button("Burst") {
            asks.push(Ask::Fail(Fail::Burst, wheel));
        }
        for (at, (name, fail)) in FAILS.iter().enumerate() {
            if at % 3 != 0 {
                ui.same_line();
            }
            if ui.button(name) {
                asks.push(Ask::Fail(*fail, wheel));
            }
        }
    }

    if ui.collapsing_header("Conditions", TreeNodeFlags::DEFAULT_OPEN) {
        let mut engine = parts.wear.engine;
        if ui
            .slider_config("Engine", 0.0, 1.0)
            .display_format("%.2f")
            .build(&mut engine)
        {
            asks.push(Ask::Engine(engine));
        }
        if parts.wear.seized {
            ui.same_line();
            ui.text("seized");
            ui.same_line();
            if ui.small_button("Free it") {
                asks.push(Ask::Engine(parts.wear.engine));
            }
        }
        if let Some(mut heat) = temperature
            && ui
                .slider_config("Coolant temperature", HEAT.0, HEAT.1)
                .display_format("%.0f C")
                .build(&mut heat)
        {
            asks.push(Ask::Heat(heat));
        }
        ui.separator();
        for (slot, (place, fit)) in fittings.slots.iter().zip(&parts.slots).enumerate() {
            let _id = ui.push_id_usize(slot);
            let Some(fit) = fit else {
                ui.text_disabled(format!("{} is off", place.id));
                continue;
            };
            let mut condition = fit.condition;
            if ui
                .slider_config(&place.id, 0.0, 100.0)
                .display_format("%.0f %%")
                .build(&mut condition)
            {
                asks.push(Ask::Part(slot, condition));
            }
            match fit.puncture {
                Some(left) if left > 0.0 => {
                    ui.same_line();
                    ui.text("leaking");
                }
                Some(_) => {
                    ui.same_line();
                    ui.text("flat");
                }
                None => {}
            }
        }
    }

    if ui.collapsing_header("Fluids", TreeNodeFlags::DEFAULT_OPEN) && fluids(ui, def, parts) {
        commands.queue_handled(WakeBody(vehicle), bevy::ecs::error::ignore);
    }

    if ui.collapsing_header("What wear said", TreeNodeFlags::DEFAULT_OPEN) {
        said.log(ui, "wear said", LOG_LINES, Some(Topic::Wear));
    }

    for ask in asks {
        commands.queue(move |world: &mut World| apply(world, vehicle, ask));
    }
}

/// Does what a widget asked, for this vehicle.
pub(super) fn apply(world: &mut World, vehicle: Entity, ask: Ask) {
    let Some(id) = world.get::<Vehicle>(vehicle).map(|vehicle| vehicle.def) else {
        return;
    };
    match ask {
        Ask::Scale(scale) => {
            let mut defs = world.resource_mut::<Definitions>();
            if let Some(wear) = defs.get_mut(id).wear.as_mut() {
                wear.wear_scale = scale.max(0.0);
            }
            return;
        }
        Ask::Clock(times) => {
            world.resource_mut::<WearClock>().0 = times;
            return;
        }
        Ask::Heat(to) => {
            if let Some(mut drivetrain) = world.get_mut::<Drivetrain>(vehicle) {
                drivetrain.temperature = to.clamp(HEAT.0, HEAT.1);
            }
            return;
        }
        _ => {}
    }
    let def = world.resource::<Definitions>().get(id).clone();
    let (Some(fittings), Some(wear)) = (&def.fittings, &def.wear) else {
        return;
    };
    let air_c = world
        .get_resource::<WeatherState>()
        .map_or(8.0, |air| air.temperature);
    let Some(mut parts) = world.get::<Parts>(vehicle).cloned() else {
        return;
    };
    let mut events = Vec::new();
    let set = |parts: &mut Parts, role: Role, condition: f32| {
        if let Some(fit) = fittings
            .role(role)
            .and_then(|slot| parts.slots[slot].as_mut())
        {
            fit.condition = condition;
        }
    };
    match ask {
        Ask::Seed(seed) => parts.wear.reseed(seed),
        Ask::Engine(to) => {
            let to = to.clamp(0.0, 1.0);
            if to >= parts.wear.engine {
                (parts.wear.seized, parts.wear.kits) = (false, 0);
            }
            parts.wear.engine = to;
        }
        Ask::Part(slot, to) => {
            if let Some(fit) = parts.slots.get_mut(slot).and_then(Option::as_mut) {
                fit.condition = to.clamp(0.0, 100.0);
            }
        }
        Ask::Fail(fail, wheel) => match fail {
            Fail::SlowPuncture | Fail::Burst => {
                let slow = fail == Fail::SlowPuncture;
                step::puncture(&def, &mut parts, wheel, slow, &mut events);
            }
            Fail::Radiator => set(&mut parts, Role::Radiator, 30.0),
            Fail::Oil => parts.wear.oil_leak = wear.impacts.oil_leak_lps,
            Fail::Fuel => parts.wear.fuel_leak[0] = true,
            Fail::Overheat => {
                if let Some(mut drivetrain) = world.get_mut::<Drivetrain>(vehicle) {
                    drivetrain.temperature = wear.heat.boil_c + 1.0;
                }
            }
            Fail::Seize => step::seize(&mut parts, &mut events),
            Fail::Lamps => {
                for (lamp, broken) in parts.wear.lamps_broken.iter_mut().enumerate() {
                    if !*broken {
                        *broken = true;
                        events.push(Event::LampBroken(lamp));
                    }
                }
            }
            Fail::Plugs => set(&mut parts, Role::Plugs, 15.0),
            Fail::TiredBattery => set(&mut parts, Role::Battery, 10.0),
            Fail::FlatBattery => parts.charge = 0.05,
            Fail::Mend => {
                parts.wear = Wear::new(parts.wear.seed);
                for fit in parts.slots.iter_mut().flatten() {
                    (fit.condition, fit.puncture) = (100.0, None);
                }
            }
        },
        Ask::Age => {
            let mut run = world.get::<WearRun>(vehicle).cloned().unwrap_or_default();
            let mut temperature = world
                .get::<Drivetrain>(vehicle)
                .map_or(air_c, |drivetrain| drivetrain.temperature);
            let day = Day { air_c, choke: 0.0 };
            age::drive(
                &def,
                &mut parts,
                &mut run,
                &mut temperature,
                &age::MIXED,
                &day,
                (3600.0, 0.5),
                &mut events,
            );
            // It is parked again after its hour: the engine as it was.
            parts.wear.run_for = 0.0;
            if let Some(mut drivetrain) = world.get_mut::<Drivetrain>(vehicle) {
                drivetrain.temperature = temperature;
            }
        }
        Ask::Scale(_) | Ask::Clock(_) | Ask::Heat(_) => return,
    }
    if let Some(mut now) = world.get_mut::<Parts>(vehicle) {
        *now = parts;
    }
    tell(world, vehicle, &events);
    world
        .commands()
        .queue_handled(WakeBody(vehicle), bevy::ecs::error::ignore);
    world.flush();
}

/// The readers of the wear's messages.
type WearSaid<'w, 's> = (
    MessageReader<'w, 's, Misfire>,
    MessageReader<'w, 's, SteamStarted>,
    MessageReader<'w, 's, SteamStopped>,
    MessageReader<'w, 's, EngineSeized>,
    MessageReader<'w, 's, StarterClick>,
    MessageReader<'w, 's, TyrePunctured>,
    MessageReader<'w, 's, TyreFlat>,
    MessageReader<'w, 's, ImpactTaken>,
    MessageReader<'w, 's, LeakStarted>,
    MessageReader<'w, 's, LeakStopped>,
    MessageReader<'w, 's, LampBroken>,
    MessageReader<'w, 's, RepairStarted>,
    MessageReader<'w, 's, RepairEnded>,
);

/// Keeps what wear and failure say, for the sounds of handoff V9 and
/// the smoke of V10.
fn listen(
    time: Res<Time>,
    mut said: ResMut<Said>,
    (
        mut misfires,
        mut steam,
        mut steam_gone,
        mut seized,
        mut clicks,
        mut punctured,
        mut flat,
        mut impacts,
        mut leaking,
        mut leaked,
        mut lamps,
        mut repairing,
        mut repaired,
    ): WearSaid,
) {
    let mut heard: Vec<String> = Vec::new();
    // Misfires come many a second: one line for the lot.
    let mut missed: Vec<(Entity, u32)> = Vec::new();
    for said in misfires.read() {
        match missed
            .iter_mut()
            .find(|(vehicle, _)| *vehicle == said.vehicle)
        {
            Some((_, turns)) => *turns += said.turns,
            None => missed.push((said.vehicle, said.turns)),
        }
    }
    heard.extend(
        missed
            .into_iter()
            .map(|(vehicle, turns)| format!("{vehicle} misfire: {turns} turns")),
    );
    heard.extend(
        steam
            .read()
            .map(|said| format!("{} steam started", said.vehicle)),
    );
    heard.extend(
        steam_gone
            .read()
            .map(|said| format!("{} steam stopped", said.vehicle)),
    );
    heard.extend(
        seized
            .read()
            .map(|said| format!("{} engine seized", said.vehicle)),
    );
    heard.extend(
        clicks
            .read()
            .map(|said| format!("{} starter click", said.vehicle)),
    );
    heard.extend(punctured.read().map(|said| {
        format!(
            "{} tyre punctured: wheel {}, {}",
            said.vehicle,
            said.wheel,
            if said.slow { "slow" } else { "burst" }
        )
    }));
    heard.extend(
        flat.read()
            .map(|said| format!("{} tyre flat: wheel {}", said.vehicle, said.wheel)),
    );
    heard.extend(impacts.read().map(|said| {
        format!(
            "{} impact: {:?}, {:.0}",
            said.vehicle, said.zone, said.strength
        )
    }));
    heard.extend(
        leaking
            .read()
            .map(|said| format!("{} leak started: {:?}", said.vehicle, said.leak)),
    );
    heard.extend(
        leaked
            .read()
            .map(|said| format!("{} leak stopped: {:?}", said.vehicle, said.leak)),
    );
    heard.extend(
        lamps
            .read()
            .map(|said| format!("{} lamp broken: {}", said.vehicle, said.lamp)),
    );
    heard.extend(
        repairing
            .read()
            .map(|said| format!("{} repair started: {:?}", said.vehicle, said.job)),
    );
    heard.extend(repaired.read().map(|said| {
        format!(
            "{} repair ended: {:?}, {}",
            said.vehicle,
            said.job,
            if said.done { "done" } else { "given up" }
        )
    }));
    said.hear(time.elapsed_secs(), Topic::Wear, heard);
}
