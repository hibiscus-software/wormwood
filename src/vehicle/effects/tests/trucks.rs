/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tests of the trucks' effects (handoff VT1b): what the jeep's tests
//! say of the jeep, said of each truck's own block; what the trucks
//! have that the jeep has not (a diesel, lenses of more kinds, a
//! windshield in two panes, a bed with or without its cover, wheels in
//! one another's ruts); and the pools with a jeep and both trucks.

use bevy::prelude::*;

use super::{FRAME, Rig, clear, kinds, spawn};
use crate::vehicle::{
    controls::cab::Cab,
    definition::{
        Definitions, VehicleDef,
        audio::Place,
        controls::LitBy,
        effects::{EffectsDef, LampKind},
    },
    dynamics::RunningGear,
    effects::{
        Air, EffectsState, EyeAt, Forced, Kind, Switches, Tuning, VehicleEffects, exhaust, glass,
        lamps, panes, wet, wheels,
    },
    parts::{PourStarted, work::Job},
    powertrain::{Backfire, EngineStarted, EngineState},
    wear::{ImpactTaken, LampBroken, SteamStarted, TyrePunctured, WearState, Zone},
};
use crate::{
    effects::pool::Particle, vehicle::definition::parts::Reservoir, world::terrain::Surface,
};

const TRUCKS: [&str; 2] = ["gaz66", "ural4320"];
/// The one with a diesel, three axles and fog lamps.
const DIESEL: &str = "ural4320";

fn defs() -> &'static Definitions {
    static DEFS: std::sync::OnceLock<Definitions> = std::sync::OnceLock::new();
    DEFS.get_or_init(Definitions::load)
}

fn def_of(id: &str) -> &'static VehicleDef {
    defs().get(defs().find(id).expect("it is defined"))
}

fn block_of(id: &str) -> &'static EffectsDef {
    def_of(id).effects.as_ref().expect("it has effects")
}

fn rolls(rig: &mut Rig, surface: Surface, ms: f32) {
    let radius = def_of(rig.id).wheels.radius;
    let mut gear = rig.gear();
    gear.speed = ms;
    for wheel in &mut gear.wheels {
        wheel.surface = Some(surface);
        wheel.spin = ms / radius;
    }
}

/// Each state and each message asks for its own effect and for no other
/// on each truck, as on the jeep; and the diesel has soot and no
/// backfire.
#[test]
fn each_state_of_a_truck_makes_its_effect_and_no_other() {
    type Row = (&'static str, fn(&mut Rig), &'static [Kind]);
    let rows: [Row; 22] = [
        ("standing, engine off", |_| {}, &[]),
        ("running warm", |rig| rig.run(), &[Kind::Haze]),
        (
            "running cold",
            |rig| {
                rig.run();
                rig.engine().temperature = 20.0;
            },
            &[Kind::Haze, Kind::Vapour],
        ),
        (
            "a worn engine",
            |rig| {
                rig.run();
                rig.wear().smoke = 0.6;
            },
            &[Kind::Haze, Kind::Smoke],
        ),
        (
            "EngineStarted",
            |rig| {
                let vehicle = rig.jeep;
                rig.app.world_mut().write_message(EngineStarted { vehicle });
            },
            &[Kind::Puff],
        ),
        (
            "the throttle opened sharply",
            |rig| {
                rig.run();
                rig.frames(0.2);
                rig.engine().throttle = 1.0;
            },
            &[Kind::Haze, Kind::Puff],
        ),
        ("steam", |rig| rig.wear().steam = 0.8, &[Kind::Steam]),
        (
            "SteamStarted",
            |rig| {
                let vehicle = rig.jeep;
                rig.app.world_mut().write_message(SteamStarted { vehicle });
            },
            &[Kind::Steam],
        ),
        (
            "a coolant leak, parked",
            |rig| rig.wear().coolant_leak = true,
            &[Kind::Drip, Kind::Stain],
        ),
        (
            "an oil leak, parked",
            |rig| rig.wear().oil_leak = true,
            &[Kind::Drip, Kind::Stain],
        ),
        (
            "a fuel leak, on the move",
            |rig| {
                rig.wear().fuel_leak = true;
                rolls(rig, Surface::Tarmac, 5.0);
            },
            &[Kind::Drip],
        ),
        (
            "PourStarted",
            |rig| {
                let vehicle = rig.jeep;
                let job = Job::Pour(Reservoir::Fuel(0));
                rig.app
                    .world_mut()
                    .write_message(PourStarted { vehicle, job });
            },
            &[Kind::Pour],
        ),
        (
            "a burst (TyrePunctured)",
            |rig| {
                let vehicle = rig.jeep;
                let burst = TyrePunctured {
                    vehicle,
                    wheel: 1,
                    slow: false,
                };
                rig.app.world_mut().write_message(burst);
            },
            &[Kind::Burst],
        ),
        (
            "ImpactTaken",
            |rig| {
                let vehicle = rig.jeep;
                let blow = ImpactTaken {
                    vehicle,
                    zone: Zone::Front,
                    strength: 40.0,
                };
                rig.app.world_mut().write_message(blow);
            },
            &[Kind::Impact],
        ),
        (
            "LampBroken",
            |rig| {
                let vehicle = rig.jeep;
                rig.app
                    .world_mut()
                    .write_message(LampBroken { vehicle, lamp: 0 });
            },
            &[Kind::Glass],
        ),
        (
            "headlamps in clear air",
            |rig| {
                rig.look_from(true);
                rig.cab().head = 1;
            },
            &[Kind::LensGlow],
        ),
        (
            "headlamps in fog",
            |rig| {
                rig.look_from(true);
                rig.cab().head = 1;
                rig.air(|air| air.extinction = 0.01);
            },
            &[Kind::LensGlow, Kind::Beam],
        ),
        (
            "brake lamps",
            |rig| {
                rig.look_from(false);
                rig.cab().tail = 2;
            },
            &[Kind::LensGlow],
        ),
        (
            "reversing lamps",
            |rig| {
                rig.look_from(false);
                rig.cab().reverse = true;
            },
            &[Kind::LensGlow],
        ),
        ("rain", |rig| rig.air(|air| air.rain = 10.0), &[Kind::Drops]),
        (
            "rolling on dry gravel",
            |rig| rolls(rig, Surface::Gravel, 14.0),
            &[Kind::Dust],
        ),
        (
            "a flat tyre on tarmac at speed",
            |rig| {
                rolls(rig, Surface::Tarmac, 10.0);
                rig.gear().wheels[0].fitted = false;
            },
            &[Kind::Sparks],
        ),
    ];
    for id in TRUCKS {
        let mut rig = Rig::of(id);
        for (name, set, wanted) in rows {
            rig.fresh();
            set(&mut rig);
            rig.frames(3.0);
            assert_eq!(rig.asked().kinds(), kinds(wanted), "{id}: {name}");
        }

        // Under load: the diesel's soot, and nothing more from petrol.
        rig.fresh();
        rig.run();
        rig.engine().load = 0.9;
        rig.frames(3.0);
        let wanted: &[Kind] = if id == DIESEL {
            &[Kind::Haze, Kind::Soot]
        } else {
            &[Kind::Haze]
        };
        assert_eq!(rig.asked().kinds(), kinds(wanted), "{id}: under load");

        // A backfire is the petrol engine's alone.
        rig.fresh();
        let vehicle = rig.jeep;
        rig.app.world_mut().write_message(Backfire { vehicle });
        rig.frames(1.0);
        let wanted: &[Kind] = if id == DIESEL { &[] } else { &[Kind::Backfire] };
        assert_eq!(rig.asked().kinds(), kinds(wanted), "{id}: Backfire");
    }
}

/// The diesel's smoke: none below half load, thicker to full load,
/// black; grey when it is worn; and no flash at its pipe.
#[test]
fn a_diesel_smokes_black_under_load() {
    let def = &block_of(DIESEL).exhaust;
    assert!(def.backfire.is_none());
    assert!(block_of("gaz66").exhaust.backfire.is_some());
    assert!((def.fuel.from_load - 0.5).abs() < 1e-6 && def.fuel.alpha > 0.1);
    let dark = |colour: (f32, f32, f32)| colour.0.max(colour.1).max(colour.2);
    assert!(
        dark(def.fuel.colour) < 0.1 && dark(def.puff.colour) < 0.1,
        "black"
    );
    let (r, g, b) = def.smoke.colour;
    assert!(
        (r - b).abs() < 0.03 && (r - g).abs() < 0.03,
        "grey when worn"
    );
    // More of it, and larger, than the jeep's.
    let jeep = &block_of("uaz469").exhaust;
    assert!(def.rate.1 > jeep.rate.1 && def.puff_quads > jeep.puff_quads);
    assert!(def.smoke.size_m.1 > jeep.smoke.size_m.1);

    let soot = |load: f32| {
        let mut rig = Rig::of(DIESEL);
        rig.run();
        rig.engine().load = load;
        rig.frames(2.0);
        rig.asked().of(Kind::Soot)
    };
    let (idle, half, most, full) = (soot(0.1), soot(0.5), soot(0.75), soot(1.0));
    assert_eq!((idle, half), (0, 0));
    assert!(most > 5 && full > most + 10, "{most} then {full}");

    // The pipe's end is on the right behind the cab; the flash of a
    // backfire that is not in the data is not made.
    let pipe = exhaust::Pipe {
        at: Vec3::new(1.089, 0.861, 0.436),
        way: Vec3::X,
        carried: Vec3::ZERO,
    };
    let tuning = Tuning::from_repository();
    let mut effects = VehicleEffects::new(&tuning.limits);
    let on = Switches::default();
    let mut out = effects.emit(&on);
    assert!(exhaust::backfire(def, &pipe, &mut out).is_none());
}

/// Every lens glows in its turn and in its own colour: markers with the
/// lights and not with the brake, brake lamps with the brake alone,
/// reversing lamps in reverse, fog and spot lamps by what the data says
/// lights them.
#[test]
fn every_lens_of_a_truck_glows_in_its_turn() {
    for id in TRUCKS {
        let def = &block_of(id).glow;
        let off = lamps::Lit::default();
        let lit = |lit: lamps::Lit, kind| lamps::glow_of(def, kind, &lit).copied();
        let lights = lamps::Lit { head: 1, ..off };
        let braking = lamps::Lit { tail: 2, ..off };
        assert_eq!(lit(lights, LampKind::Marker), Some(def.tail));
        assert!(
            lit(braking, LampKind::Marker).is_none(),
            "no flare with the brake"
        );
        assert_eq!(lit(braking, LampKind::Brake), Some(def.brake));
        assert!(lit(lamps::Lit { tail: 1, ..off }, LampKind::Brake).is_none());
        let reversing = lamps::Lit {
            reverse: true,
            ..off
        };
        assert_eq!(lit(reversing, LampKind::Reverse), def.reverse);
        assert!(def.reverse.is_some_and(|glow| glow.colour.2 > 0.8), "white");
        assert!(lit(off, LampKind::Reverse).is_none());
        let spot = lamps::Lit { spot: true, ..off };
        assert_eq!(lit(spot, LampKind::Spot), def.spot);
        assert!(def.spot.is_some() && lit(lights, LampKind::Spot).is_none());
        assert!(!reversing.dark() && !spot.dark() && off.dark());
    }

    // In the game, counting the glows. From in front, with the lights
    // on: the headlamps and the amber markers.
    let flares = |rig: &mut Rig| {
        rig.app.update();
        rig.app.world().resource::<VehicleEffects>().flares.clone()
    };
    let amber = |flare: &crate::vehicle::effects::Flare| {
        flare.colour.y > flare.colour.x * 0.3 && flare.colour.z < flare.colour.x * 0.3
    };
    let red = |flare: &crate::vehicle::effects::Flare| flare.colour.y < flare.colour.x * 0.2;
    // (id, markers at the front, fog lamps, spot lamps)
    for (id, markers, fog, spot) in [("gaz66", 2, 0, 1), ("ural4320", 5, 2, 2)] {
        let mut rig = Rig::of(id);
        rig.look_from(true);
        assert!(flares(&mut rig).is_empty(), "{id}");
        rig.cab().head = 1;
        let seen = flares(&mut rig);
        assert_eq!(seen.len(), 2 + markers, "{id}: lights, from in front");
        assert_eq!(
            seen.iter().filter(|flare| amber(flare)).count(),
            markers,
            "{id}"
        );
        // The fog and spot lamps: by the cab's state, or held from the
        // Effects page.
        rig.cab().fog = true;
        assert_eq!(flares(&mut rig).len(), 2 + markers + fog, "{id}: fog");
        rig.cab().fog = false;
        rig.app.insert_resource(Forced {
            fog: true,
            spot: true,
            ..default()
        });
        assert_eq!(flares(&mut rig).len(), 2 + markers + fog + spot, "{id}");
        rig.app.insert_resource(Forced::default());

        // From behind: two red markers with the lights; the brake lamps
        // beside them with the pedal, lights on or off; the reversing
        // lamps, white; one indicator.
        rig.look_from(false);
        let seen = flares(&mut rig);
        assert_eq!(seen.len(), 2, "{id}: lights, from behind");
        assert!(seen.iter().all(red), "{id}");
        rig.cab().tail = 2;
        assert_eq!(flares(&mut rig).len(), 4, "{id}: braking");
        rig.cab().head = 0;
        assert_eq!(flares(&mut rig).len(), 2, "{id}: braking, lights off");
        rig.cab().tail = 0;
        rig.cab().reverse = true;
        let seen = flares(&mut rig);
        assert_eq!(seen.len(), 2, "{id}: reversing");
        assert!(
            seen.iter()
                .all(|flare| flare.colour.z > flare.colour.x * 0.8)
        );
        rig.cab().reverse = false;
        rig.cab().turn_lit = (true, false);
        // The three-axle truck's model has no indicator lens at the back.
        let behind = usize::from(id != DIESEL);
        assert_eq!(
            flares(&mut rig).len(),
            behind,
            "{id}: indicator, from behind"
        );
        rig.look_from(true);
        assert_eq!(flares(&mut rig).len(), 1, "{id}: indicator, from in front");
    }

    // What lights the fog and spot lamps is the data's; and each of
    // the others.
    let mut cab = Cab::default();
    cab.lamp_share = 1.0;
    cab.head = 2;
    cab.tail = 2;
    cab.reverse = true;
    for (by, lit) in [
        (LitBy::Nothing, false),
        (LitBy::Lights, true),
        (LitBy::Bright, true),
        (LitBy::Brake, true),
        (LitBy::Reverse, true),
        (LitBy::Fog, false),
        (LitBy::Spot, false),
    ] {
        assert_eq!(cab.lit_by(by), lit, "{by:?}");
    }
    let mut flat = cab;
    flat.lamp_share = 0.0;
    assert!(!flat.lit_by(LitBy::Lights), "nothing without the battery");
    // The three-axle truck's fog lamps come on with its headlamps
    // (handoff V8); nothing switches a spot lamp or a searchlight yet.
    for id in TRUCKS {
        let lamps = &def_of(id).chassis.as_ref().unwrap().controls.lamps;
        let fog = if id == DIESEL {
            LitBy::Lights
        } else {
            LitBy::Nothing
        };
        assert_eq!((lamps.fog, lamps.spot), (fog, LitBy::Nothing), "{id}");
        assert!(
            lamps.more.iter().any(|group| group.by == LitBy::Spot),
            "{id}"
        );
    }
}

/// The three-axle truck's fog lamps come on with its headlamps, by the
/// cab's own rule (handoff V8): lights on, their lenses are lit, they
/// glow and they throw their beams; lights off, none of the three.
#[test]
fn the_fog_lamps_come_on_with_the_headlamps() {
    let lamps_of = &def_of(DIESEL).chassis.as_ref().unwrap().controls.lamps;
    let block = block_of(DIESEL);
    for (head, lit) in [(0, false), (1, true), (2, true), (0, false)] {
        let mut cab = Cab::default();
        cab.lamp_share = 1.0;
        cab.head = head;
        cab.light_the_rest(lamps_of.fog, lamps_of.spot);
        assert_eq!((cab.fog, cab.spot), (lit, false), "head {head}");
        // The lenses of the group the data lights `by: Fog`.
        assert_eq!(cab.lit_by(LitBy::Fog), lit, "the lenses, head {head}");
        let seen = lamps::Lit {
            head,
            fog: cab.fog,
            spot: cab.spot,
            ..default()
        };
        assert_eq!(
            lamps::glow_of(&block.glow, LampKind::Fog, &seen).is_some(),
            lit,
            "the glow, head {head}"
        );
        // A lamp throws its beam while it glows.
        let glows = lamps::glow_of(&block.glow, LampKind::Fog, &seen).is_some();
        assert_eq!(
            glows && lamps::beam_of(&block.beam, LampKind::Fog, &seen).is_some(),
            lit,
            "the beam, head {head}"
        );
        assert!(lamps::glow_of(&block.glow, LampKind::Spot, &seen).is_none());
    }
    // A flat battery lights nothing.
    let mut flat = Cab::default();
    flat.head = 1;
    flat.light_the_rest(lamps_of.fog, lamps_of.spot);
    assert!(!flat.fog);
}

/// The fog lamps throw beams of their own in thick air, shorter, wider
/// and lower than a dipped headlamp's; the spot lamps and markers throw
/// none.
#[test]
fn fog_lamps_throw_their_own_beams() {
    let def = &block_of(DIESEL).beam;
    let off = lamps::Lit::default();
    let fog = lamps::Lit { fog: true, ..off };
    let (shape, main) = lamps::beam_of(def, LampKind::Fog, &fog).expect("a fog lamp's beam");
    assert!(!main);
    assert!(shape.0 < def.dipped.0 && shape.1 > def.dipped.1 && shape.2 > def.dipped.2);
    for kind in [
        LampKind::Spot,
        LampKind::Marker,
        LampKind::Brake,
        LampKind::Reverse,
    ] {
        assert!(lamps::beam_of(def, kind, &fog).is_none(), "{kind:?}");
    }
    assert!(block_of("gaz66").beam.fog_lamp.is_none());
    let lamp = (Vec3::new(0.76, 1.04, -3.36), Vec3::NEG_Z, Vec3::Y);
    let low = lamps::cone_of(def, (shape, false), (0.5, 1.0, 1.0), lamp).unwrap();
    let dipped = lamps::cone(def, false, (0.5, 1.0, 1.0), lamp).unwrap();
    assert!(low.way.y < dipped.way.y && low.spread > dipped.spread && low.long < dipped.long);

    let cones = |rig: &mut Rig| {
        rig.frames(0.1);
        rig.app.world().resource::<VehicleEffects>().cones.len()
    };
    let mut rig = Rig::of(DIESEL);
    rig.air(|air| air.extinction = 0.01);
    assert_eq!(cones(&mut rig), 0);
    rig.cab().fog = true;
    assert_eq!(cones(&mut rig), 2, "the fog lamps alone");
    rig.cab().head = 1;
    assert_eq!(cones(&mut rig), 4, "and the headlamps");
    rig.cab().spot = true;
    assert_eq!(cones(&mut rig), 4, "a spot lamp has no cone");
    rig.air(|air| air.extinction = 0.0002);
    assert_eq!(cones(&mut rig), 0, "none in clear air");
}

/// Each truck's windshield is two panes with an arm each: the blade
/// stays on its own pane all the way across, clears what it sweeps and
/// leaves the other pane and the corners wet; and the arm of the model
/// turns in the plane of its glass.
#[test]
fn each_wiper_sweeps_its_own_pane() {
    for id in TRUCKS {
        let def = def_of(id);
        let glass_def = &block_of(id).glass;
        let wiped: Vec<usize> = (0..glass_def.panes.len())
            .filter(|&number| glass_def.panes[number].wiped)
            .collect();
        assert_eq!(wiped, [0, 1], "{id}");
        let wipers = &def.chassis.as_ref().unwrap().controls.wipers;
        assert_eq!(wipers.arms.len(), glass_def.blades_deg.len());
        let mut swept_way = Vec::new();
        for number in wiped {
            let pane = &glass_def.panes[number];
            // A pane's frame is square and its `out` is outward.
            let (right, up, out) = (pane.right(), pane.up(), pane.out());
            assert!(
                right.dot(up).abs() < 0.01 && right.cross(up).dot(out) < -0.99,
                "{id}"
            );
            assert!(out.z < -0.9, "{id}: it faces forward");
            let arms = glass::arms(def, glass_def, number);
            assert_eq!(arms.len(), 1, "{id} pane {number}");
            let arm = arms[0];
            assert_eq!(arm.index, number, "{id}: the left arm on the left pane");
            let (w, h) = pane.half;
            // The blade, heel and tip, at every degree of the sweep.
            let across = (arm.sweep.1 - arm.sweep.0).abs();
            assert!(across > 60.0, "{id}: {across} degrees");
            for step in 0..=across as usize {
                let lies = arm.lies(step as f32 / across).to_radians();
                for along in [glass_def.blade_m.0, glass_def.blade_m.1] {
                    let at = arm.pivot + Vec2::from_angle(lies) * along;
                    assert!(
                        at.x.abs() <= w + 0.01 && at.y.abs() <= h + 0.01,
                        "{id} pane {number}: the blade is at {at} of ({w}, {h}) after {step} \
                         degrees"
                    );
                }
            }
            swept_way.push((arm.sweep.1 - arm.sweep.0).signum());

            // A sweep in sixty steps over a soaked pane.
            let mut grid = glass::Grid {
                wet: vec![1.0; glass::COLS * glass::ROWS],
                ..default()
            };
            for step in 0..60 {
                let at = |step: usize| arm.lies(step as f32 / 60.0);
                glass::wipe(
                    glass_def,
                    pane,
                    &mut grid,
                    arm.pivot,
                    (at(step), at(step + 1)),
                );
            }
            let swept = 1.0 - grid.mean();
            println!(
                "{id} pane {number}: spindle at ({:.3}, {:.3}) m of its middle, the blade from \
                 {:.1} to {:.1} degrees, {:.0}% of the pane swept",
                arm.pivot.x,
                arm.pivot.y,
                arm.lies(0.0),
                arm.lies(1.0),
                swept * 100.0
            );
            assert!((0.35..0.9).contains(&swept), "{id}: {swept} of the pane");
            let middle = arm.pivot
                + Vec2::from_angle(arm.lies(0.5).to_radians())
                    * (glass_def.blade_m.0 + glass_def.blade_m.1)
                    * 0.5;
            assert_eq!(grid.at(pane, middle), 0.0, "{id}: under the blade");

            // The spindle of the model turns about the glass's normal.
            let part = def
                .parts
                .iter()
                .find(|part| part.node == wipers.arms[arm.index].0)
                .expect("the arm is a part");
            let node = def.model.index(&part.node).unwrap();
            let own = part.pivot.map_or(Vec3::Z, |pivot| Vec3::from(pivot.axis));
            let axis = def.model.rest_to_root(node).rotation * own.normalize();
            assert!(
                axis.dot(-out) > 0.999,
                "{id}: the arm turns {:.1} degrees off its glass",
                axis.dot(-out).clamp(-1.0, 1.0).acos().to_degrees()
            );
        }
        assert!(
            swept_way[0] * swept_way[1] < 0.0,
            "{id}: the arms are mirrored"
        );

        // In the game: both panes fill in heavy rain, and both are
        // cleared by a pass of the wipers.
        let mut rig = Rig::of(id);
        rig.air(|air| air.rain = 30.0);
        rig.frames(20.0);
        let panes = |rig: &Rig| {
            let state = rig.app.world().get::<EffectsState>(rig.jeep).unwrap();
            state.glass.panes.clone()
        };
        let before = panes(&rig);
        assert!(before[0].mean() > 0.95 && before[1].mean() > 0.95, "{id}");
        for frame in 0..160 {
            let phase = (frame % 80) as f32 / 40.0;
            rig.cab().wiper_sweep = if phase <= 1.0 { phase } else { 2.0 - phase };
            rig.app.update();
        }
        let after = panes(&rig);
        for number in [0, 1] {
            let pane = &glass_def.panes[number];
            let arm = glass::arms(def, glass_def, number)[0];
            let middle = arm.pivot + Vec2::from_angle(arm.lies(0.5).to_radians()) * 0.3;
            assert!(after[number].at(pane, middle) < 0.25, "{id} pane {number}");
            assert!(after[number].mean() < 0.75, "{id} pane {number}");
        }
        // The door glass is not wiped.
        assert!(after[2].mean() > 0.9 || !glass_def.panes[2].wiped);
        assert!(after[glass_def.panes.len() - 1].mean() > 0.3, "{id}");
    }
}

/// The triangles of a truck's rain cover as it is drawn at full detail,
/// in the vehicle's frame: the meshes whose material is in `wet.cover`,
/// less what the options left off hide.
fn cover(def: &VehicleDef, without: &[&str]) -> Vec<[Vec3; 3]> {
    use serde_json::Value;
    let path = crate::core::tiered_textures::on_disk(&def.finishes[0].levels[0]);
    let file: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let index = |value: &Value| value.as_u64().unwrap() as usize;
    let wet = &def.effects.as_ref().unwrap().wet;
    let hidden: Vec<&str> = def
        .options
        .iter()
        .filter(|option| without.contains(&option.id.as_str()))
        .flat_map(|option| option.nodes.iter().map(String::as_str))
        .collect();
    let mut buffers = std::collections::HashMap::new();
    let mut bytes = |buffer: usize| -> &'static [u8] {
        buffers.entry(buffer).or_insert_with(|| {
            let uri = file["buffers"][buffer]["uri"].as_str().unwrap();
            let read = std::fs::read(path.parent().unwrap().join(uri)).unwrap();
            &*read.leak()
        })
    };
    // An accessor's numbers, `width` to an element.
    let mut numbers = |accessor: &Value, width: usize| -> Vec<f32> {
        let view = &file["bufferViews"][index(&accessor["bufferView"])];
        let data = bytes(index(&view["buffer"]));
        let start = view["byteOffset"].as_u64().unwrap_or(0) as usize
            + accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
        let size = match accessor["componentType"].as_u64().unwrap() {
            5121 => 1,
            5123 => 2,
            _ => 4,
        };
        let float = accessor["componentType"] == 5126;
        let stride = view["byteStride"].as_u64().unwrap_or((size * width) as u64) as usize;
        let mut out = Vec::new();
        for at in 0..index(&accessor["count"]) {
            for part in 0..width {
                let from = start + at * stride + part * size;
                let mut raw = [0u8; 4];
                raw[..size].copy_from_slice(&data[from..from + size]);
                out.push(if float {
                    f32::from_le_bytes(raw)
                } else {
                    u32::from_le_bytes(raw) as f32
                });
            }
        }
        out
    };
    let mut triangles = Vec::new();
    let mut open: Vec<(usize, Transform)> = file["scenes"][0]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|root| (index(root), Transform::IDENTITY))
        .collect();
    while let Some((at, above)) = open.pop() {
        let node = &file["nodes"][at];
        if node["name"]
            .as_str()
            .is_some_and(|name| hidden.contains(&name))
        {
            continue;
        }
        let three = |value: &Value, or: Vec3| {
            value.as_array().map_or(or, |list| {
                Vec3::new(
                    list[0].as_f64().unwrap() as f32,
                    list[1].as_f64().unwrap() as f32,
                    list[2].as_f64().unwrap() as f32,
                )
            })
        };
        let rotation = node["rotation"].as_array().map_or(Quat::IDENTITY, |list| {
            let of = |axis: usize| list[axis].as_f64().unwrap() as f32;
            Quat::from_xyzw(of(0), of(1), of(2), of(3))
        });
        let placed = above
            * Transform {
                translation: three(&node["translation"], Vec3::ZERO),
                rotation,
                scale: three(&node["scale"], Vec3::ONE),
            };
        for child in node["children"].as_array().into_iter().flatten() {
            open.push((index(child), placed));
        }
        let Some(mesh) = node["mesh"].as_u64() else {
            continue;
        };
        for primitive in file["meshes"][mesh as usize]["primitives"]
            .as_array()
            .unwrap()
        {
            let material = file["materials"][index(&primitive["material"])]["name"]
                .as_str()
                .unwrap();
            if !wet::role(wet, material).1 {
                continue;
            }
            let points: Vec<Vec3> = numbers(
                &file["accessors"][index(&primitive["attributes"]["POSITION"])],
                3,
            )
            .chunks(3)
            .map(|point| placed.transform_point(Vec3::new(point[0], point[1], point[2])))
            .collect();
            let corners = numbers(&file["accessors"][index(&primitive["indices"])], 1);
            for triangle in corners.chunks(3) {
                triangles.push([
                    points[triangle[0] as usize],
                    points[triangle[1] as usize],
                    points[triangle[2] as usize],
                ]);
            }
        }
    }
    triangles
}

/// Whether rain that falls straight down is kept off `point` by any of
/// the triangles: one of them is over it.
fn covered(cover: &[[Vec3; 3]], point: Vec3) -> bool {
    cover.iter().any(|[a, b, c]| {
        let flat = |at: Vec3| Vec2::new(at.x, at.z);
        let (p, a2, b2, c2) = (flat(point), flat(*a), flat(*b), flat(*c));
        let area = (b2 - a2).perp_dot(c2 - a2);
        if area.abs() < 1e-9 {
            return false;
        }
        let u = (b2 - p).perp_dot(c2 - p) / area;
        let v = (c2 - p).perp_dot(a2 - p) / area;
        let w = 1.0 - u - v;
        u >= -1e-4 && v >= -1e-4 && w >= -1e-4 && a.y * u + b.y * v + c.y * w > point.y
    })
}

/// Rain stays out of both cabs and from under a bed's cover, and falls
/// into a bed that has none: by the meshes the rain's depth view is
/// given as cover (`wet.cover`), cast straight down as it casts. And
/// which materials get wet.
#[test]
fn rain_stays_out_of_the_cabs_and_from_under_the_cover() {
    // (id, a metre over the bed's deck at its middle, under the deck)
    for (id, deck, under) in [
        ("gaz66", Vec3::new(0.0, 1.5, 1.2), Vec3::new(0.0, 0.7, 1.2)),
        (
            "ural4320",
            Vec3::new(0.0, 1.7, 2.0),
            Vec3::new(0.0, 0.8, 2.0),
        ),
    ] {
        let def = def_of(id);
        let block = block_of(id);
        let fitted = cover(def, &[]);
        let bare = cover(def, &["cover"]);
        assert!(fitted.len() > bare.len() && bare.len() > 1000, "{id}");
        // In the cab: a grid of points through the box the cab's inside
        // is, at the height of a lap and of a head, from the
        // windshield's upper edge back. Ahead of that edge the only
        // thing overhead is the glass, which is no cover (it writes no
        // depth), as on the jeep: the strip over the dashboard.
        let (least, most) = block.cab_box(def).expect("its cab");
        let edge = block
            .glass
            .panes
            .iter()
            .filter(|pane| pane.wiped)
            .map(|pane| (pane.at() + pane.up() * pane.half.1).z)
            .fold(f32::MIN, f32::max);
        assert!(edge > least.z && edge < least.z + 0.5, "{id}: {edge}");
        println!(
            "{id}: the windshield's upper edge is {:.2} m behind the front of the cab's box",
            edge - least.z
        );
        let (mut inside, mut dry) = (0, 0);
        for across in 0..=8 {
            for along in 0..=8 {
                for height in [0.35, 0.75] {
                    let share = Vec3::new(0.1 + 0.8 * across as f32 / 8.0, height, 0.0);
                    let mut point = least + (most - least) * share;
                    point.z = edge + 0.03 + (most.z - 0.05 - edge - 0.03) * along as f32 / 8.0;
                    inside += 1;
                    let kept = covered(&fitted, point) && covered(&bare, point);
                    if !kept {
                        println!("{id}: rain reaches {point}");
                    }
                    dry += usize::from(kept);
                }
            }
        }
        println!("{id}: {dry} of {inside} points in the cab are under cover");
        assert_eq!(dry, inside, "{id}: rain in the cab");
        // Each seat's head.
        for seat in &def.seats {
            if !seat.id.contains("driver") && !seat.id.contains("passenger") {
                continue;
            }
            let head = def
                .model
                .index(&seat.socket)
                .map(|node| def.model.rest_to_root(node).translation + Vec3::Y * 0.7);
            if let Some(head) = head.filter(|head| head.z < least.z.max(most.z)) {
                assert!(covered(&bare, head), "{id}: rain on the {} seat", seat.id);
            }
        }
        // The bed: dry under its cover, rained into without it, over
        // its whole deck; and dry under the deck either way.
        for (dx, dz) in [
            (0.13, 0.1),
            (-0.7, 0.9),
            (0.7, -0.9),
            (0.6, 0.6),
            (-0.6, -0.6),
        ] {
            let point = deck + Vec3::new(dx, 0.0, dz);
            assert!(
                covered(&fitted, point),
                "{id}: rain under the cover at {point}"
            );
            assert!(
                !covered(&bare, point),
                "{id}: no rain in the open bed at {point}"
            );
            let below = under + Vec3::new(dx, 0.0, dz);
            assert!(
                covered(&bare, below),
                "{id}: rain under the deck at {below}"
            );
        }
        // Beside the truck it rains.
        assert!(!covered(&fitted, Vec3::new(3.0, 1.0, 0.0)));

        // What gets wet: paint a little, boards and canvas more; the
        // cab's inside, the glass and the lenses not at all.
        let wet = &block.wet;
        let (cab, covers) = wet::role(wet, "Cab");
        assert!(cab.is_some_and(|porosity| porosity < 0.1) && covers, "{id}");
        let (canvas, covers) = wet::role(wet, "Canvas");
        assert!(
            canvas.is_some_and(|porosity| porosity > 0.2) && covers,
            "{id}"
        );
        assert!(
            wet::role(wet, "Platform")
                .0
                .is_some_and(|porosity| porosity > 0.2)
        );
        for dry in ["Interior", "Glass", "LampHead", "LampTail", "Markings"] {
            assert_eq!(wet::role(wet, dry), (None, false), "{id}: {dry}");
        }
    }

    // Under the glass (handoff V8): each pane's outline is drawn into
    // the rain's view (`panes`), so the strip under a windshield is
    // dry on all three vehicles. Points a centimetre inside each
    // windshield pane, across it and up it, and the dashboard 0.3 m
    // below each: all under cover with the panes, and some of them
    // under nothing but the glass.
    for id in ["uaz469", "gaz66", "ural4320"] {
        let def = def_of(id);
        let hull = cover(def, &[]);
        let mut with_glass = hull.clone();
        for pane in &block_of(id).glass.panes {
            let [a, b, c, d] = panes::corners(pane);
            with_glass.extend([[a, b, c], [a, c, d]]);
        }
        let (mut points, mut were_wet) = (0, 0);
        for pane in block_of(id).glass.panes.iter().filter(|pane| pane.wiped) {
            let normal = pane.right().cross(pane.up());
            let inward = if normal.dot(pane.out()) > 0.0 {
                -normal
            } else {
                normal
            };
            for across in -2..=2 {
                for up in -2..=2 {
                    let on_glass = pane.at()
                        + pane.right() * (pane.half.0 * 0.4 * across as f32)
                        + pane.up() * (pane.half.1 * 0.4 * up as f32)
                        + inward * 0.01;
                    for point in [on_glass, on_glass - Vec3::Y * 0.3] {
                        points += 1;
                        were_wet += usize::from(!covered(&hull, point));
                        assert!(
                            covered(&with_glass, point),
                            "{id}: rain through the windshield at {point}"
                        );
                    }
                }
            }
        }
        println!(
            "{id}: {points} points under the windshield are dry; {were_wet} of them were \
             rained on before the glass was cover"
        );
        assert!(were_wet > 0, "{id}: the glass is the only cover somewhere");
    }
}

/// What drifts into the cab the eye is in is not drawn, by the box of
/// the truck's own block.
#[test]
fn nothing_is_drawn_inside_a_trucks_cab() {
    for id in TRUCKS {
        let mut rig = Rig::of(id);
        let (least, most) = block_of(id).cab_box(def_of(id)).expect("its cab");
        let seat = (least + most) * 0.5;
        rig.run();
        rig.wear().steam = 1.0;
        let puff = |at: Vec3| Particle {
            at,
            life: 10.0,
            ..default()
        };
        let add = |rig: &mut Rig| {
            let mut effects = rig.app.world_mut().resource_mut::<VehicleEffects>();
            effects.dust.add(puff(seat + Vec3::X * 0.2));
            effects.dust.add(puff(Vec3::new(0.0, 1.0, 9.0)));
        };
        let inside = |rig: &Rig| {
            let own = |at: Vec3| at.cmpge(least).all() && at.cmple(most).all();
            let effects = rig.app.world().resource::<VehicleEffects>();
            let live = effects.dust.live();
            (live.iter().filter(|quad| own(quad.at)).count(), live.len())
        };
        add(&mut rig);
        rig.app.update();
        assert_eq!(inside(&rig).0, 1, "{id}: from outside it is drawn");
        rig.app.insert_resource(EyeAt(Some(seat)));
        rig.frames(1.0);
        let (within, all) = inside(&rig);
        assert_eq!(within, 0, "{id}");
        assert!(all > 10, "{id}");
    }
}

/// Each truck's block holds together: a lamp for every lens, each where
/// its lens is, the pipe's end where the pipe ends, the steam's panel
/// and every pane's panel the truck's own.
#[test]
fn the_trucks_data_is_whole() {
    // (id, head, red markers, amber markers, brake, reverse, left
    // indicators, fog, spot)
    let rows = [
        ("gaz66", [2, 2, 2, 2, 2, 2, 0, 1]),
        ("ural4320", [2, 2, 5, 2, 2, 1, 2, 2]),
    ];
    for (id, wanted) in rows {
        let def = def_of(id);
        let block = block_of(id);
        let count = |kind: fn(&LampKind) -> bool, amber: Option<bool>| {
            block
                .lamps
                .iter()
                .filter(|lamp| kind(&lamp.kind))
                .filter(|lamp| amber.is_none_or(|amber| lamp.colour.is_some() == amber))
                .count()
        };
        let counted = [
            count(|kind| matches!(kind, LampKind::Head(_)), None),
            count(|kind| *kind == LampKind::Marker, Some(false)),
            count(|kind| *kind == LampKind::Marker, Some(true)),
            count(|kind| *kind == LampKind::Brake, None),
            count(|kind| *kind == LampKind::Reverse, None),
            count(|kind| *kind == LampKind::TurnLeft, None),
            count(|kind| *kind == LampKind::Fog, None),
            count(|kind| *kind == LampKind::Spot, None),
        ];
        assert_eq!(counted, wanted, "{id}");
        assert_eq!(
            count(|kind| *kind == LampKind::TurnLeft, None),
            count(|kind| *kind == LampKind::TurnRight, None)
        );
        assert_eq!(count(|kind| *kind == LampKind::Tail, None), 0, "{id}");
        let half = Vec3::from(block.wheels.body_half);
        let middle = Vec3::from(block.wheels.body_at);
        for lamp in &block.lamps {
            // A lamp named by a node is at that node, which the model
            // has; and every lamp is on the hull, facing out of it.
            if let Place::Node(node) = &lamp.at {
                assert!(def.model.has(node), "{id}: no node {node}");
            }
            let at = EffectsDef::point(def, &lamp.at);
            let off = (at - middle).abs() - half;
            assert!(
                off.max_element() < 0.25,
                "{id}: a lamp at {at} is off the hull"
            );
            let facing = Vec3::from(lamp.facing);
            let out = match lamp.kind {
                LampKind::Marker if lamp.colour.is_none() => facing.z > 0.9,
                LampKind::Brake | LampKind::Reverse => facing.z > 0.9,
                LampKind::TurnLeft => facing.x <= 0.0,
                LampKind::TurnRight => facing.x >= 0.0,
                _ => facing.z < -0.5,
            };
            assert!(out, "{id}: the lamp at {at} faces {facing}");
            let rear = matches!(lamp.kind, LampKind::Brake | LampKind::Reverse);
            assert!(!rear || at.z > 2.5, "{id}: {at}");
        }
        // The headlamps: left then right, at the nose.
        let head = |side: usize| EffectsDef::point(def, &block.lamps[side].at);
        assert!(
            head(0).x < -0.5 && head(1).x > 0.5 && head(0).z < -2.4,
            "{id}"
        );

        // The pipe ends at the side, between the axles, under the bed,
        // and blows outward.
        let pipe = EffectsDef::point(def, &block.exhaust.pipe);
        let way = Vec3::from(block.exhaust.way);
        assert!(
            pipe.x.abs() > 0.85 && pipe.y < 1.0 && pipe.z > 0.0,
            "{id}: {pipe}"
        );
        assert!(way.x * pipe.x > 0.0 && way.y == 0.0, "{id}");

        // Steam: the panel that opens over the engine; vents ahead of
        // the bed; drips under the engine and each tank, above ground.
        assert!(def.panel(&block.steam.hood).is_some(), "{id}");
        assert!(block.steam.vents.len() >= 4, "{id}");
        let leaks = &block.leaks;
        assert!(
            leaks.coolant.at.2 < leaks.oil.at.2,
            "{id}: the radiator is ahead"
        );
        for drip in [&leaks.coolant, &leaks.oil].into_iter().chain(&leaks.fuel) {
            assert!(drip.at.1 > 0.4 && drip.at.1 < 1.2, "{id}: {:?}", drip.at);
        }
        let tanks = def
            .chassis
            .as_ref()
            .map_or(0, |chassis| chassis.powertrain.tanks);
        assert_eq!(leaks.fuel.len(), tanks, "{id}: a drip under each tank");

        // Glass: every pane's panel is one of the truck's.
        for pane in &block.glass.panes {
            if let Some(panel) = &pane.panel {
                assert!(def.panel(panel).is_some(), "{id}: no panel {panel}");
            }
        }
        // Wheels: more than the jeep's, and a hull around the wheels.
        assert!(block.wheels.throw > 1.0, "{id}");
        for centre in &def.rig.wheel_centres {
            let off = (*centre - middle).abs() - half;
            assert!(
                off.x < 0.0 && off.z < 0.0,
                "{id}: a wheel outside the hull's box"
            );
        }
        assert!(crate::vehicle::debug::effects::strengths(block).len() > 20);
    }
    // The wrecks have none.
    for (_, def) in defs().iter() {
        if def.id.ends_with("_wreck") {
            assert!(def.effects.is_none(), "{}", def.id);
        }
    }
}

/// A second of a vehicle rolling at 50 km/h on dry gravel, everything
/// its wheels asked for as dust: all of its wheels, and those of one
/// side (one rut).
fn dust_of(id: &str) -> (u32, u32) {
    let tuning = Tuning::from_repository();
    let def = def_of(id);
    let block = block_of(id);
    let mut gear = RunningGear::new(def);
    let rest = def.mass_kg * crate::vehicle::effects::GRAVITY / gear.wheels.len() as f32;
    gear.speed = 50.0 / 3.6;
    for wheel in &mut gear.wheels {
        wheel.grounded = true;
        wheel.load = rest;
        wheel.surface = Some(Surface::Gravel);
        wheel.spin = gear.speed / def.wheels.radius;
    }
    let wheels = wheels::wheels_of(
        def,
        &GlobalTransform::IDENTITY,
        &gear,
        |_| false,
        |_| 0.0,
        None,
    );
    let on = Switches::default();
    let (mut all, mut rut) = (0, 0);
    for (index, wheel) in wheels.iter().enumerate() {
        let mut effects = VehicleEffects::new(&tuning.limits);
        let mut kept = wheels::WheelKept {
            load_was: wheel.load,
            ..default()
        };
        for _ in 0..60 {
            let mut out = effects.emit(&on);
            let carried = wheel.forward * wheel.speed;
            wheels::throws(
                &tuning,
                &block.wheels,
                wheel,
                carried,
                1.0,
                &mut kept,
                FRAME,
                &mut out,
            );
        }
        let dust = effects.asked.of(Kind::Dust);
        all += dust;
        if def.rig.wheel_centres[index].x < 0.0 {
            rut += dust;
        }
    }
    (all, rut)
}

/// The three-axle truck does not raise three times the jeep's dust from
/// one rut: the wheels that roll in the first one's track lift a share
/// of what it does, by the data's `follow`.
#[test]
fn a_rut_gives_less_than_three_jeeps_dust() {
    let (jeep, jeep_rut) = dust_of("uaz469");
    let follow = |id: &str| {
        let def = def_of(id);
        let gear = RunningGear::new(def);
        wheels::wheels_of(
            def,
            &GlobalTransform::IDENTITY,
            &gear,
            |_| false,
            |_| 0.0,
            None,
        )
        .iter()
        .map(|wheel| wheel.lifts)
        .collect::<Vec<_>>()
    };
    // The jeep's rear wheels lift the whole, as before.
    assert_eq!(follow("uaz469"), [1.0; 4]);
    assert_eq!(follow("gaz66"), [1.0; 4]);
    let share = block_of(DIESEL).wheels.follow;
    assert!(share < 1.0);
    let lifts = follow(DIESEL);
    assert_eq!(lifts.len(), 6);
    assert_eq!(
        lifts.iter().filter(|&&lifts| lifts == 1.0).count(),
        2,
        "{lifts:?}"
    );
    assert_eq!(lifts.iter().filter(|&&lifts| lifts == share).count(), 4);
    for id in TRUCKS {
        let (all, rut) = dust_of(id);
        let block = block_of(id);
        println!(
            "{id} at 50 km/h on dry gravel: {all} quads of dust a second ({:.2} of the jeep's \
             {jeep}), {rut} from one rut ({:.2} of the jeep's {jeep_rut}); throw {}, follow {}",
            all as f32 / jeep as f32,
            rut as f32 / jeep_rut as f32,
            block.wheels.throw,
            block.wheels.follow,
        );
        let times = rut as f32 / jeep_rut as f32;
        assert!(times > 1.2 && times < 2.2, "{id}: {times} times the jeep's");
    }
}

/// A jeep and both trucks side by side at speed on dry gravel at night
/// in rain and fog with everything on, for twenty seconds: nothing ever
/// holds more than its count. And what the scene costs, printed for
/// the record: the middle frame of each run.
#[test]
fn the_pools_hold_with_a_jeep_and_both_trucks() {
    use std::time::Instant;
    let busy = |rig: &mut Rig, vehicles: &[(Entity, &str)]| {
        rig.air(|air| {
            air.rain = 12.0;
            air.extinction = 0.004;
            air.wind = Vec3::X * 3.0;
        });
        rig.app.insert_resource(Forced {
            fog: true,
            spot: true,
            ..default()
        });
        for &(vehicle, id) in vehicles {
            let radius = def_of(id).wheels.radius;
            let world = rig.app.world_mut();
            let at = world.get::<GlobalTransform>(vehicle).unwrap().translation();
            let mut engine = world.get_mut::<EngineState>(vehicle).unwrap();
            engine.running = true;
            engine.rpm = 3200.0;
            engine.load = 0.9;
            engine.temperature = 20.0;
            let mut wear = world.get_mut::<WearState>(vehicle).unwrap();
            wear.smoke = 0.8;
            wear.steam = 1.0;
            wear.oil_leak = true;
            let mut cab = world.get_mut::<Cab>(vehicle).unwrap();
            cab.head = 2;
            cab.tail = 2;
            cab.reverse = true;
            cab.turn_lit = (true, true);
            let mut gear = world.get_mut::<RunningGear>(vehicle).unwrap();
            gear.speed = 22.0;
            for (index, wheel) in gear.wheels.iter_mut().enumerate() {
                wheel.surface = Some(Surface::Gravel);
                wheel.spin = 30.0 / radius;
                wheel.point = at + Vec3::new(index as f32 * 0.5, 0.0, 0.0);
            }
        }
    };
    let measure = |rig: &mut Rig, vehicles: &[(Entity, &str)], frames: usize| {
        let mut most = (0, 0);
        let mut took = Vec::with_capacity(frames);
        for frame in 0..frames {
            if frame % 30 == 0 {
                for &(vehicle, _) in vehicles {
                    rig.app.world_mut().write_message(Backfire { vehicle });
                }
            }
            let from = Instant::now();
            rig.app.update();
            took.push(from.elapsed().as_secs_f64() * 1e3);
            let effects = rig.app.world().resource::<VehicleEffects>();
            let limits = effects.limits();
            assert!(effects.glow.live().len() <= limits.glow);
            assert!(effects.dust.live().len() <= limits.dust);
            assert!(effects.stains.len() <= limits.stains);
            assert!(effects.skids.len() <= limits.skids);
            assert!(effects.flares.len() <= limits.lamps);
            assert!(effects.cones.len() <= limits.beams);
            assert!(effects.glass.len() <= limits.drops);
            most = (
                most.0
                    .max(effects.glow.live().len() + effects.dust.live().len()),
                most.1
                    .max(effects.flares.len() + effects.cones.len() + effects.glass.len()),
            );
        }
        // The middle frame: other work on the machine does not move it.
        took.sort_by(f64::total_cmp);
        (took[frames / 2], most)
    };
    let idle = {
        let mut rig = Rig::new();
        measure(&mut rig, &[], 600).0
    };
    let mut alone = Vec::new();
    for id in ["uaz469", "gaz66", "ural4320"] {
        let mut rig = Rig::of(id);
        let one = [(rig.jeep, id)];
        busy(&mut rig, &one);
        let (ms, most) = measure(&mut rig, &one, 1200);
        alone.push(format!(
            "{id} alone {:.4} ms, {} pooled quads, {} others",
            ms - idle,
            most.0,
            most.1
        ));
    }
    // The eye is beside the jeep, the trucks beyond it.
    let mut rig = Rig::new();
    let mut all = vec![(rig.jeep, "uaz469")];
    for (index, id) in TRUCKS.into_iter().enumerate() {
        let at = Vec3::new((index + 1) as f32 * 6.0, 0.0, 0.0);
        all.push((spawn(&mut rig.app, id, at), id));
    }
    rig.frames(0.1);
    busy(&mut rig, &all);
    let (ms, most) = measure(&mut rig, &all, 1200);
    let limits = *rig.app.world().resource::<VehicleEffects>().limits();
    println!(
        "vehicle effects with the trucks, logic for a frame (the app's own {idle:.4} ms taken \
         off): {}; a jeep and both trucks together {:.4} ms, {} pooled quads of {}, {} others of {}",
        alone.join("; "),
        ms - idle,
        most.0,
        limits.glow + limits.dust,
        most.1,
        limits.lamps + limits.beams + limits.drops,
    );
    // Every lamp of the three is counted, not cut off by the count.
    let lenses: usize = all.iter().map(|(_, id)| block_of(id).lamps.len()).sum();
    assert!(
        lenses <= limits.lamps,
        "{lenses} lenses for {} glows",
        limits.lamps
    );
    let _: Air = clear();
}
