/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tests of the vehicles' effects (handoff V10): what each state and
//! message asks of the pools, the wheels' table as numbers, the exhaust
//! in the wind, the lamps from near and far, the glass under the
//! wipers, and that nothing ever holds more than its count. The trucks'
//! (handoff VT1b) are in `trucks`.

mod trucks;

use std::time::Duration;

use bevy::{prelude::*, time::TimeUpdateStrategy};

use super::{
    Air, Asked, EffectsState, EyeAt, Forced, Kind, Scene, StillAir, Switches, Tuning,
    VehicleEffects, build_logic, draw, exhaust, glass, lamps, steam, wet, wheels,
};
use crate::{
    effects::{
        draw::{Buffers, Eye},
        pool::Pool,
    },
    vehicle::{
        Vehicle,
        access::panels::Panels,
        controls::cab::Cab,
        definition::{
            Definitions, VehicleDef,
            effects::{EffectsDef, LampKind},
            parts::Reservoir,
        },
        dynamics::RunningGear,
        parts::{PourStarted, PourStopped, work::Job},
        powertrain::{Backfire, EngineStarted, EngineState},
        tests::jeep_def,
        wear::{ImpactTaken, LampBroken, SteamStarted, TyrePunctured, WearState, Zone},
    },
    world::terrain::Surface,
};

const FRAME: f32 = 1.0 / 60.0;
/// Beside the jeep, outside it, within reach of everything.
const BESIDE: Vec3 = Vec3::new(-4.0, 1.5, 0.0);

/// Clear, dry, mild, still air at night.
fn clear() -> Air {
    Air {
        wind: Vec3::ZERO,
        rain: 0.0,
        temperature: 10.0,
        extinction: 0.0002,
        night: 1.0,
    }
}

fn block() -> &'static EffectsDef {
    jeep_def().effects.as_ref().expect("the jeep has effects")
}

struct Rig {
    app: App,
    /// The vehicle the rig is about, and which it is.
    jeep: Entity,
    id: &'static str,
}

impl Rig {
    fn new() -> Self {
        Self::of("uaz469")
    }

    /// A rig about one vehicle of this definition.
    fn of(id: &'static str) -> Self {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
                FRAME,
            )))
            .insert_resource(Definitions::load())
            .insert_resource(EyeAt(Some(BESIDE)))
            .insert_resource(StillAir(clear()));
        build_logic(&mut app, Tuning::from_repository());
        let jeep = spawn(&mut app, id, Vec3::ZERO);
        let mut rig = Self { app, jeep, id };
        rig.settle();
        rig
    }

    /// Two frames, so that the jeep has its state; and nothing asked.
    fn settle(&mut self) {
        self.app.update();
        self.app.update();
        let limits = *self.app.world().resource::<VehicleEffects>().limits();
        self.app
            .insert_resource(VehicleEffects::new(&limits))
            .insert_resource(Forced::default())
            .insert_resource(EyeAt(Some(BESIDE)))
            .insert_resource(StillAir(clear()));
    }

    /// Looks at the jeep from in front of it, or from behind.
    fn look_from(&mut self, ahead: bool) {
        let z = if ahead { -15.0 } else { 15.0 };
        self.app
            .insert_resource(EyeAt(Some(Vec3::new(-3.0, 1.2, z))));
    }

    /// A new jeep in place of the old, standing with its engine off.
    fn fresh(&mut self) {
        self.app.world_mut().despawn(self.jeep);
        self.jeep = spawn(&mut self.app, self.id, Vec3::ZERO);
        self.settle();
    }

    fn frames(&mut self, seconds: f32) {
        for _ in 0..(seconds / FRAME).ceil() as usize {
            self.app.update();
        }
    }

    fn asked(&self) -> Asked {
        self.app.world().resource::<VehicleEffects>().asked
    }

    fn engine(&mut self) -> Mut<'_, EngineState> {
        self.app.world_mut().get_mut(self.jeep).expect("an engine")
    }

    fn wear(&mut self) -> Mut<'_, WearState> {
        self.app.world_mut().get_mut(self.jeep).expect("its wear")
    }

    fn cab(&mut self) -> Mut<'_, Cab> {
        self.app.world_mut().get_mut(self.jeep).expect("a cab")
    }

    fn gear(&mut self) -> Mut<'_, RunningGear> {
        self.app.world_mut().get_mut(self.jeep).expect("its wheels")
    }

    fn run(&mut self) {
        let mut engine = self.engine();
        engine.running = true;
        engine.rpm = 800.0;
        engine.temperature = 85.0;
    }

    fn air(&mut self, change: impl FnOnce(&mut Air)) {
        change(&mut self.app.world_mut().resource_mut::<StillAir>().0);
    }
}

/// A complete vehicle of definition `id` at `at`, on dry tarmac, its
/// engine off.
fn spawn(app: &mut App, id: &str, at: Vec3) -> Entity {
    let defs = app.world().resource::<Definitions>();
    let id = defs.find(id).expect("it is defined");
    let def = defs.get(id);
    let mut gear = RunningGear::new(def);
    let rest = def.mass_kg * super::GRAVITY / gear.wheels.len() as f32;
    for wheel in &mut gear.wheels {
        wheel.grounded = true;
        wheel.load = rest;
        wheel.surface = Some(Surface::Tarmac);
        wheel.point = at;
        wheel.centre = at + Vec3::Y * def.wheels.radius;
    }
    let mut cab = Cab::default();
    cab.lamp_share = 1.0;
    let bundle = (
        Vehicle { def: id, finish: 0 },
        GlobalTransform::from_translation(at),
        EngineState::default(),
        WearState::default(),
        gear,
        cab,
        Panels::closed(def),
    );
    app.world_mut().spawn(bundle).id()
}

fn kinds(list: &[Kind]) -> Vec<Kind> {
    let mut list = list.to_vec();
    list.sort_by_key(|kind| kind.index());
    list
}

/// Each state and each message asks for its own effect and for no
/// other: a row for each, counting what was asked of the pools.
#[test]
fn each_state_makes_its_effect_and_no_other() {
    type Row = (&'static str, fn(&mut Rig), &'static [Kind]);
    let rows: [Row; 25] = [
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
            "running warm in cold air",
            |rig| {
                rig.run();
                rig.air(|air| air.temperature = -2.0);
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
        (
            "Backfire",
            |rig| {
                let vehicle = rig.jeep;
                rig.app.world_mut().write_message(Backfire { vehicle });
            },
            &[Kind::Backfire],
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
                let mut gear = rig.gear();
                gear.speed = 5.0;
                for wheel in &mut gear.wheels {
                    wheel.spin = 5.0 / 0.39;
                }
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
            "a slow puncture",
            |rig| {
                let vehicle = rig.jeep;
                let slow = TyrePunctured {
                    vehicle,
                    wheel: 1,
                    slow: true,
                };
                rig.app.world_mut().write_message(slow);
            },
            &[],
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
            "headlamps, seen from behind",
            |rig| {
                rig.look_from(false);
                rig.cab().head = 2;
            },
            &[],
        ),
        ("rain", |rig| rig.air(|air| air.rain = 10.0), &[Kind::Drops]),
        (
            "rolling on dry gravel",
            |rig| {
                let mut gear = rig.gear();
                gear.speed = 14.0;
                for wheel in &mut gear.wheels {
                    wheel.surface = Some(Surface::Gravel);
                    wheel.spin = 14.0 / 0.39;
                }
            },
            &[Kind::Dust],
        ),
        (
            "a flat tyre on tarmac at speed",
            |rig| {
                let mut gear = rig.gear();
                gear.speed = 10.0;
                for wheel in &mut gear.wheels {
                    wheel.spin = 10.0 / 0.39;
                }
                gear.wheels[0].fitted = false;
            },
            &[Kind::Sparks],
        ),
    ];
    let mut rig = Rig::new();
    for (name, set, wanted) in rows {
        rig.fresh();
        set(&mut rig);
        rig.frames(3.0);
        assert_eq!(rig.asked().kinds(), kinds(wanted), "{name}");
    }

    // Pouring stops when it is told to.
    rig.fresh();
    let vehicle = rig.jeep;
    let job = Job::Pour(Reservoir::Coolant);
    rig.app
        .world_mut()
        .write_message(PourStarted { vehicle, job });
    rig.frames(0.5);
    rig.app
        .world_mut()
        .write_message(PourStopped { vehicle, job });
    rig.frames(0.1);
    let poured = rig.asked().of(Kind::Pour);
    rig.frames(1.0);
    assert!(poured > 10 && rig.asked().of(Kind::Pour) == poured);

    // An effect that is switched off asks for nothing.
    rig.fresh();
    rig.run();
    rig.wear().steam = 1.0;
    let mut switches = Switches::default();
    switches.0[Kind::Steam.index()] = false;
    rig.app.insert_resource(switches);
    rig.frames(1.0);
    assert_eq!(rig.asked().kinds(), [Kind::Haze]);
    rig.app.insert_resource(Switches::default());

    // A state held from the Effects page is as the state itself.
    rig.fresh();
    rig.app.insert_resource(Forced {
        steam: Some(1.0),
        leaks: [false, true, false],
        ..default()
    });
    rig.frames(4.0);
    assert_eq!(
        rig.asked().kinds(),
        kinds(&[Kind::Steam, Kind::Drip, Kind::Stain])
    );
}

/// Beyond its reach a vehicle has no effects but the glow of its lamps;
/// and with more vehicles than the data's crowd each makes less.
#[test]
fn effects_stop_with_distance_and_thin_in_a_crowd() {
    let mut rig = Rig::new();
    rig.run();
    rig.wear().steam = 1.0;
    rig.cab().head = 2;
    rig.air(|air| air.extinction = 0.004);
    rig.app
        .insert_resource(EyeAt(Some(Vec3::new(0.0, 1.5, -(block().reach_m + 50.0)))));
    rig.frames(1.0);
    assert_eq!(rig.asked().kinds(), [Kind::LensGlow]);

    rig.app.insert_resource(EyeAt(Some(BESIDE)));
    rig.frames(0.1);
    assert_eq!(rig.app.world().resource::<Scene>().scale, 1.0);
    for index in 1..5 {
        spawn(
            &mut rig.app,
            "uaz469",
            Vec3::new(index as f32 * 6.0, 0.0, 0.0),
        );
    }
    rig.frames(0.1);
    let scene = *rig.app.world().resource::<Scene>();
    assert_eq!(scene.within, 5);
    assert!((scene.scale - block().crowd / 5.0).abs() < 1e-6);
}

fn pools(tuning: &Tuning) -> VehicleEffects {
    VehicleEffects::new(&tuning.limits)
}

/// A second of one wheel: what it asked for, by kind.
fn a_second(tuning: &Tuning, wheel: &wheels::Wheel) -> Asked {
    let mut effects = pools(tuning);
    let on = Switches::default();
    let mut kept = wheels::WheelKept {
        load_was: wheel.load,
        in_water: wheel.depth >= tuning.water.from_m,
        ..default()
    };
    let carried = wheel.forward * wheel.speed;
    for _ in 0..60 {
        let mut out = effects.emit(&on);
        wheels::throws(
            tuning,
            &block().wheels,
            wheel,
            carried,
            1.0,
            &mut kept,
            FRAME,
            &mut out,
        );
    }
    effects.asked
}

fn rolling(surface: Surface, wetness: f32, kmh: f32) -> wheels::Wheel {
    wheels::Wheel {
        surface: Some(surface),
        wetness,
        speed: kmh / 3.6,
        ..default()
    }
}

/// The same, its tread going 6 m/s faster than the road.
fn spinning(surface: Surface, wetness: f32, kmh: f32) -> wheels::Wheel {
    wheels::Wheel {
        tread: Vec3::Z * 6.0,
        slip: 3.0,
        ..rolling(surface, wetness, kmh)
    }
}

/// The handoff's table as numbers: quads a second a wheel at 20, 50 and
/// 80 km/h, rolling and spinning, on each ground dry and wet. Printed
/// for the record.
#[test]
fn the_wheels_throw_by_ground_and_wetness() {
    let tuning = Tuning::from_repository();
    let of = |wheel: &wheels::Wheel, kind: Kind| a_second(&tuning, wheel).of(kind);
    println!("quads a second a wheel: rolling at 20, 50, 80 km/h | spinning at 20, 50, 80 km/h");
    for surface in [
        Surface::Tarmac,
        Surface::Gravel,
        Surface::Grass,
        Surface::Mud,
        Surface::Sand,
    ] {
        for (wet, wetness) in [("dry", 0.0), ("wet", 1.0)] {
            let mut line = format!("{:>6} {wet}:", surface.name());
            for make in [rolling, spinning] {
                for kmh in [20.0, 50.0, 80.0] {
                    let asked = a_second(&tuning, &make(surface, wetness, kmh));
                    let all: Vec<String> = asked
                        .kinds()
                        .into_iter()
                        .map(|kind| format!("{} {}", kind.name(), asked.of(kind)))
                        .collect();
                    line += &format!(" [{}]", all.join(", "));
                }
                line += " |";
            }
            println!("{line}");
        }
    }

    let (dry, wet) = (0.0, 1.0);
    // Tarmac: nothing rolling dry, smoke only in a hard skid; wet, fine
    // spray from about 30 km/h that grows with speed.
    for kmh in [20.0, 50.0, 80.0] {
        assert!(
            a_second(&tuning, &rolling(Surface::Tarmac, dry, kmh))
                .kinds()
                .is_empty()
        );
    }
    let mild = wheels::Wheel {
        tread: Vec3::Z * 2.0,
        ..rolling(Surface::Tarmac, dry, 50.0)
    };
    assert_eq!(of(&mild, Kind::TyreSmoke), 0);
    let locked = wheels::Wheel {
        tread: Vec3::NEG_Z * 13.9,
        slip: 4.0,
        ..rolling(Surface::Tarmac, dry, 50.0)
    };
    assert!(of(&locked, Kind::TyreSmoke) > 20);
    let spray = |kmh| of(&rolling(Surface::Tarmac, wet, kmh), Kind::Spray);
    assert_eq!(spray(20.0), 0);
    assert!(spray(50.0) > 5 && spray(80.0) > spray(50.0) * 2);

    // Gravel: a plume that grows with speed; wet, no dust but stones
    // and spray.
    let dust = |surface, wetness, kmh| of(&rolling(surface, wetness, kmh), Kind::Dust);
    let plume = [20.0, 50.0, 80.0].map(|kmh| dust(Surface::Gravel, dry, kmh));
    assert!(plume[0] > 2 && plume[1] > plume[0] * 2 && plume[2] > plume[1]);
    assert!(
        of(&spinning(Surface::Gravel, dry, 20.0), Kind::Dust)
            > of(&rolling(Surface::Gravel, dry, 20.0), Kind::Dust) * 2
    );
    let wet_gravel = a_second(&tuning, &rolling(Surface::Gravel, wet, 80.0));
    assert_eq!(wet_gravel.kinds(), kinds(&[Kind::Spray, Kind::Stones]));

    // Grass: almost nothing; bits of grass when a wheel spins, thrown
    // wet soil when it is wet.
    assert!(
        a_second(&tuning, &rolling(Surface::Grass, dry, 80.0))
            .kinds()
            .is_empty()
    );
    assert!(
        a_second(&tuning, &rolling(Surface::Grass, wet, 80.0))
            .kinds()
            .is_empty()
    );
    assert_eq!(
        a_second(&tuning, &spinning(Surface::Grass, dry, 20.0)).kinds(),
        [Kind::GrassBits]
    );
    assert_eq!(
        a_second(&tuning, &spinning(Surface::Grass, wet, 20.0)).kinds(),
        [Kind::Clods]
    );

    // Mud: clods, more with wheelspin; wet, the same with spray.
    let clods = |wheel: &wheels::Wheel| of(wheel, Kind::Clods);
    assert!(clods(&rolling(Surface::Mud, dry, 50.0)) > 2);
    assert!(
        clods(&spinning(Surface::Mud, dry, 50.0)) > clods(&rolling(Surface::Mud, dry, 50.0)) * 2
    );
    assert_eq!(
        a_second(&tuning, &spinning(Surface::Mud, wet, 50.0)).kinds(),
        kinds(&[Kind::Spray, Kind::Clods])
    );

    // Sand: a plume, larger and lighter than gravel's; wet, less.
    assert!(dust(Surface::Sand, dry, 50.0) >= dust(Surface::Gravel, dry, 50.0));
    let (sand, gravel) = (
        &tuning.grounds.sand.dry[0].look,
        &tuning.grounds.gravel.dry[0].look,
    );
    assert!(sand.size_m.1 > gravel.size_m.1 && sand.colour.0 > gravel.colour.0);
    assert!(dust(Surface::Sand, wet, 50.0) * 3 < dust(Surface::Sand, dry, 50.0));

    // Water: a bow wave at a front wheel by speed and depth, none at a
    // rear one, and a splash on going in.
    let ford = |kmh: f32, depth: f32, front: bool| wheels::Wheel {
        depth,
        front,
        ..rolling(Surface::Mud, wet, kmh)
    };
    let wave = |kmh, depth, front| of(&ford(kmh, depth, front), Kind::Wave);
    assert!(wave(20.0, 0.3, true) > 5);
    assert!(wave(40.0, 0.3, true) > wave(20.0, 0.3, true));
    assert!(wave(20.0, 0.3, true) > wave(20.0, 0.08, true));
    assert_eq!(wave(20.0, 0.3, false), 0);
    assert_eq!(
        a_second(&tuning, &ford(20.0, 0.3, true)).kinds(),
        [Kind::Wave]
    );
    let mut effects = pools(&tuning);
    let on = Switches::default();
    let mut kept = wheels::WheelKept::default();
    let wheel = ford(20.0, 0.3, false);
    wheels::throws(
        &tuning,
        &block().wheels,
        &wheel,
        Vec3::ZERO,
        1.0,
        &mut kept,
        FRAME,
        &mut effects.emit(&on),
    );
    let splash = effects.asked.of(Kind::Splash);
    assert!(splash > 4, "{splash}");
    wheels::throws(
        &tuning,
        &block().wheels,
        &wheel,
        Vec3::ZERO,
        1.0,
        &mut kept,
        FRAME,
        &mut effects.emit(&on),
    );
    assert_eq!(effects.asked.of(Kind::Splash), splash, "once, on going in");
}

/// What a sliding tread throws goes the way the tread moves over the
/// ground: back from a wheel that spins, ahead and low from one that is
/// locked. A hard landing puffs dust on loose dry ground only; a flat
/// tyre and a bare drum throw sparks on tarmac only.
#[test]
fn wheels_throw_the_way_the_tread_moves() {
    let tuning = Tuning::from_repository();
    let thrown = |wheel: &wheels::Wheel| {
        let mut effects = pools(&tuning);
        let on = Switches::default();
        let mut kept = wheels::WheelKept {
            load_was: wheel.load,
            ..default()
        };
        for _ in 0..60 {
            wheels::throws(
                &tuning,
                &block().wheels,
                wheel,
                wheel.forward * wheel.speed,
                1.0,
                &mut kept,
                FRAME,
                &mut effects.emit(&on),
            );
        }
        let live = effects.dust.live();
        let mean = live.iter().map(|quad| quad.velocity).sum::<Vec3>() / live.len().max(1) as f32;
        (mean, effects.asked)
    };
    // Forward is -Z. A wheel that spins at a standstill throws back.
    let spins = wheels::Wheel {
        tread: Vec3::Z * 8.0,
        ..rolling(Surface::Mud, 0.0, 0.0)
    };
    let (mean, _) = thrown(&spins);
    assert!(mean.z > 2.0 && mean.y > 0.5, "{mean}");
    // A locked wheel on gravel at 40 km/h ploughs ahead.
    let locked = wheels::Wheel {
        tread: Vec3::NEG_Z * 11.0,
        ..rolling(Surface::Gravel, 0.0, 40.0)
    };
    let (mean, _) = thrown(&locked);
    assert!(mean.z < -2.0, "{mean}");
    // What a rolling wheel lifts is left behind the vehicle.
    let (mean, _) = thrown(&rolling(Surface::Gravel, 0.0, 60.0));
    assert!(mean.z > -16.7 * 0.5, "{mean}");

    let landing = |surface, wetness| {
        let mut effects = pools(&tuning);
        let on = Switches::default();
        let mut kept = wheels::WheelKept {
            load_was: 1.0,
            ..default()
        };
        let wheel = wheels::Wheel {
            load: 3.0,
            ..rolling(surface, wetness, 0.0)
        };
        for _ in 0..3 {
            wheels::throws(
                &tuning,
                &block().wheels,
                &wheel,
                Vec3::ZERO,
                1.0,
                &mut kept,
                FRAME,
                &mut effects.emit(&on),
            );
        }
        effects.asked.of(Kind::Landing)
    };
    assert_eq!(landing(Surface::Gravel, 0.0), block().wheels.landing_quads);
    assert_eq!(landing(Surface::Gravel, 1.0), 0);
    assert_eq!(landing(Surface::Mud, 0.0), 0);

    let sparks = |surface, fitted, flat| {
        let wheel = wheels::Wheel {
            fitted,
            flat,
            ..rolling(surface, 0.0, 40.0)
        };
        a_second(&tuning, &wheel).of(Kind::Sparks)
    };
    assert_eq!(sparks(Surface::Tarmac, true, false), 0);
    assert!(sparks(Surface::Tarmac, true, true) > 3);
    assert!(sparks(Surface::Tarmac, false, false) > sparks(Surface::Tarmac, true, true) * 2);
    assert_eq!(sparks(Surface::Grass, false, false), 0);
}

/// A tyre that slides past its peak on tarmac leaves a mark, a piece
/// for each step it goes; one that rolls, or slides on gravel, leaves
/// none; and a piece fades away in a minute.
#[test]
fn a_sliding_tyre_leaves_a_mark_that_fades() {
    let mut rig = Rig::new();
    let slide = |rig: &mut Rig, surface, slip_ratio: f32| {
        rig.fresh();
        let mut gear = rig.gear();
        gear.speed = 15.0;
        for wheel in &mut gear.wheels {
            wheel.surface = Some(surface);
            wheel.slip_ratio = slip_ratio;
            // Locked: the tread slides at road speed.
            wheel.spin = if slip_ratio == 0.0 { 15.0 / 0.39 } else { 0.0 };
        }
        for frame in 0..60 {
            let at = Vec3::NEG_Z * 15.0 * FRAME * frame as f32;
            for wheel in &mut rig.gear().wheels {
                wheel.point = at;
            }
            rig.app.update();
        }
        rig.app.world().resource::<VehicleEffects>().skids.clone()
    };
    assert!(slide(&mut rig, Surface::Tarmac, 0.0).is_empty());
    assert!(slide(&mut rig, Surface::Gravel, -1.0).is_empty());
    let marks = slide(&mut rig, Surface::Tarmac, -1.0);
    // Four wheels, 15 m in a second, a piece each time a wheel has gone
    // 0.3 m or more: every other frame, half a metre.
    assert!((100..=130).contains(&marks.len()), "{}", marks.len());
    assert_eq!(rig.asked().of(Kind::Skid) as usize, marks.len());
    let piece = marks[0];
    let long = piece.corners[0].distance(piece.corners[1]);
    let wide = piece.corners[1].distance(piece.corners[2]);
    assert!((0.29..0.6).contains(&long) && (wide - jeep_def().wheels.width).abs() < 1e-3);
    let fade = block().wheels.skid_fade_s;
    assert!(draw::skid_shows(&piece, piece.at_s) > 0.3);
    assert!(
        draw::skid_shows(&piece, piece.at_s + fade * 0.5) < draw::skid_shows(&piece, piece.at_s)
    );
    assert_eq!(draw::skid_shows(&piece, piece.at_s + fade), 0.0);

    // Never more pieces than there may be.
    let most = rig.app.world().resource::<VehicleEffects>().limits().skids;
    let mut effects = rig.app.world_mut().resource_mut::<VehicleEffects>();
    for _ in 0..most * 2 {
        effects.skid(piece);
    }
    assert_eq!(effects.skids.len(), most);
}

/// The exhaust trails behind a jeep at speed and rises from one that
/// stands; it goes with the wind.
#[test]
fn exhaust_trails_rises_and_takes_the_wind() {
    let def = &block().exhaust;
    let tuning = Tuning::from_repository();
    // Two seconds of a cold engine; gives where the pipe ended up and
    // the smoke's middle.
    let run = |speed: f32, wind: Vec3| {
        let mut effects = pools(&tuning);
        let on = Switches::default();
        let mut carry = [0.0; Kind::COUNT];
        let engine = exhaust::Running {
            running: true,
            rpm: 1500.0,
            load: 0.3,
            throttle: 0.2,
            coolant_c: 10.0,
            smoke: 0.0,
        };
        let mut at = Vec3::new(-0.28, 0.45, 1.95);
        for _ in 0..120 {
            at += Vec3::NEG_Z * speed * FRAME;
            let pipe = exhaust::Pipe {
                at,
                way: Vec3::Z,
                carried: Vec3::NEG_Z * speed,
            };
            let mut out = effects.emit(&on);
            exhaust::stream(def, &engine, &pipe, 10.0, 1.0, &mut carry, FRAME, &mut out);
            effects.glow.step(FRAME, wind);
            effects.dust.step(FRAME, wind);
        }
        let live = effects.dust.live();
        assert!(live.len() > 20);
        let middle = live.iter().map(|quad| quad.at).sum::<Vec3>() / live.len() as f32;
        let behind = live.iter().all(|quad| quad.at.z > at.z - 0.3);
        (at, middle, behind)
    };
    // At 54 km/h it is strung out behind, and has hardly risen.
    let (pipe, middle, behind) = run(15.0, Vec3::ZERO);
    assert!(behind);
    assert!(middle.z - pipe.z > 5.0, "{}", middle.z - pipe.z);
    assert!(middle.y - pipe.y < 0.6);
    // Standing, it stays by the pipe and rises.
    let (pipe, middle, _) = run(0.0, Vec3::ZERO);
    assert!(
        middle.z - pipe.z < 1.5 && middle.y - pipe.y > 0.1,
        "{middle}"
    );
    // In a wind from the side it goes with the wind.
    let (_, windy, _) = run(0.0, Vec3::X * 4.0);
    assert!(windy.x - middle.x > 1.5, "{}", windy.x - middle.x);

    // Cold: all of the vapour 15 degrees under 50, none at 50; and the
    // same for air under 5 degrees.
    assert_eq!(exhaust::cold(def, 85.0, 10.0), 0.0);
    assert_eq!(exhaust::cold(def, 50.0, 10.0), 0.0);
    assert_eq!(exhaust::cold(def, 35.0, 10.0), 1.0);
    assert_eq!(exhaust::cold(def, 85.0, 0.0), 1.0);
    assert!((exhaust::cold(def, 85.0, 2.5) - 0.5).abs() < 1e-5);
    // Petrol puts out nothing more under load.
    assert_eq!(def.fuel.alpha, 0.0);
    // A foot put down is three times the throttle a second or more.
    assert!(exhaust::opened(def, 0.0, 0.1, FRAME) && !exhaust::opened(def, 0.0, 0.01, FRAME));
}

/// Smoke is thicker with engine load; steam with its strength and
/// through an open hood.
#[test]
fn smoke_and_steam_follow_their_strengths() {
    let def = &block().exhaust;
    let tuning = Tuning::from_repository();
    let smoke = |smoke: f32, load: f32| {
        let mut effects = pools(&tuning);
        let on = Switches::default();
        let mut carry = [0.0; Kind::COUNT];
        let engine = exhaust::Running {
            running: true,
            rpm: 2000.0,
            load,
            coolant_c: 85.0,
            smoke,
            ..default()
        };
        let pipe = exhaust::Pipe {
            at: Vec3::ZERO,
            way: Vec3::Z,
            carried: Vec3::ZERO,
        };
        for _ in 0..120 {
            let mut out = effects.emit(&on);
            exhaust::stream(def, &engine, &pipe, 10.0, 1.0, &mut carry, FRAME, &mut out);
        }
        let shows: f32 = effects
            .dust
            .live()
            .iter()
            .filter(|quad| quad.tag == Kind::Smoke.tag())
            .map(|quad| quad.alpha)
            .sum();
        shows
    };
    assert_eq!(smoke(0.0, 1.0), 0.0);
    assert!(smoke(0.3, 0.0) > 0.0);
    assert!(smoke(1.0, 0.0) > smoke(0.3, 0.0) * 2.0);
    assert!(smoke(1.0, 1.0) > smoke(1.0, 0.0) * 1.8);

    let steamed = |strength: f32, hood: f32| {
        let mut effects = pools(&tuning);
        let on = Switches::default();
        let mut carry = 0.0;
        for _ in 0..120 {
            let mut out = effects.emit(&on);
            steam::steam(
                &block().steam,
                (strength, hood),
                &GlobalTransform::IDENTITY,
                Vec3::ZERO,
                1.0,
                &mut carry,
                FRAME,
                &mut out,
            );
        }
        effects.asked.of(Kind::Steam)
    };
    assert_eq!(steamed(0.0, 0.0), 0);
    assert!(steamed(0.3, 0.0) > 8);
    assert!(steamed(1.0, 0.0) > steamed(0.3, 0.0) * 2);
    assert!(steamed(1.0, 1.0) > steamed(1.0, 0.0) * 3 / 2);
}

/// A parked vehicle's drips leave a stain that grows where it stands;
/// it keeps a few, and the oldest is used again.
#[test]
fn a_parked_leak_stains_the_ground() {
    let tuning = Tuning::from_repository();
    let leaks = &block().leaks;
    let mut effects = pools(&tuning);
    let on = Switches::default();
    let mut stains = Vec::new();
    let owner = Entity::from_raw_u32(3).unwrap();
    let mut drop_at = |at: Vec3, now: f32, stains: &mut Vec<super::Stain>| {
        let mut out = effects.emit(&on);
        steam::stain(
            leaks,
            &leaks.oil,
            owner,
            (at, Vec3::Y),
            now,
            48,
            stains,
            &mut out,
        );
    };
    for drop in 0..200 {
        drop_at(Vec3::ZERO, drop as f32 * 2.0, &mut stains);
    }
    assert_eq!(stains.len(), 1);
    assert!(stains[0].size > leaks.stain_m.0 * 5.0 && stains[0].size <= leaks.stain_m.1);
    // It is moved and parked again, more often than it keeps stains.
    for place in 1..10 {
        drop_at(
            Vec3::X * place as f32 * 5.0,
            1000.0 + place as f32,
            &mut stains,
        );
    }
    assert_eq!(stains.len(), leaks.stains);
    assert!(
        stains.iter().all(|stain| stain.at.x >= 30.0),
        "the oldest went"
    );

    // On the move, and standing on what does not say what it is, there
    // is no ground to stain.
    let def = jeep_def();
    let mut gear = RunningGear::new(def);
    assert!(steam::ground(&gear).is_none());
    for wheel in &mut gear.wheels {
        wheel.grounded = true;
        wheel.point.y = 2.0;
    }
    assert!(steam::ground(&gear).is_none());
    for wheel in &mut gear.wheels {
        wheel.surface = Some(Surface::Grass);
    }
    assert_eq!(steam::ground(&gear), Some((2.0, Vec3::Y)));
}

/// The lens glow: seen at a kilometre at night, not from behind, not
/// from a broken lamp; brighter and larger on main beam; red at the
/// tail; the indicators in step with the lamps themselves.
#[test]
fn lamps_glow_from_far_off_and_not_from_behind() {
    let def = &block().glow;
    let air = clear();
    let lens = (Vec3::new(0.0, 1.0, 0.0), Vec3::NEG_Z);
    let from = |eye: Vec3, glow: &_| lamps::flare(def, glow, 1.0, lens, eye, &air);
    let near = from(Vec3::new(0.0, 1.5, -10.0), &def.dipped).expect("seen from in front");
    let far = from(Vec3::new(0.0, 1.5, -1000.0), &def.dipped).expect("seen at a kilometre");
    assert_eq!(near.size, def.dipped.size_m);
    // A point of light: four thousandths of its distance across, and
    // still well above the white of the picture's tenth.
    assert!((far.size - 4.0).abs() < 1e-3);
    assert!(far.colour.max_element() > 0.5, "{}", far.colour);
    assert!(
        from(Vec3::new(0.0, 1.5, 10.0), &def.dipped).is_none(),
        "from behind"
    );
    assert!(
        from(Vec3::new(30.0, 1.5, 1.0), &def.dipped).is_none(),
        "from the side and behind"
    );
    assert!(from(Vec3::new(0.0, 1.5, -(def.far_m + 1.0)), &def.dipped).is_none());
    let main = from(Vec3::new(0.0, 1.5, -10.0), &def.main).unwrap();
    assert!(main.size > near.size && main.colour.max_element() > near.colour.max_element());
    // Fog between dims it; daylight too.
    let fog = Air {
        extinction: 0.01,
        ..air
    };
    let dimmed = lamps::flare(
        def,
        &def.dipped,
        1.0,
        lens,
        Vec3::new(0.0, 1.5, -300.0),
        &fog,
    );
    let clear_300 = from(Vec3::new(0.0, 1.5, -300.0), &def.dipped).unwrap();
    assert!(dimmed.unwrap().colour.max_element() < clear_300.colour.max_element() * 0.1);
    let day = Air { night: 0.0, ..air };
    let by_day = lamps::flare(
        def,
        &def.dipped,
        1.0,
        lens,
        Vec3::new(0.0, 1.5, -10.0),
        &day,
    );
    assert!((by_day.unwrap().colour.x - near.colour.x * def.day).abs() < 1e-4);

    let lit = |lit: lamps::Lit, kind| lamps::glow_of(def, kind, &lit).copied();
    let off = lamps::Lit::default();
    for kind in [LampKind::Head(0), LampKind::Tail, LampKind::TurnLeft] {
        assert!(lit(off, kind).is_none());
    }
    let dipped = lamps::Lit { head: 1, ..off };
    assert_eq!(lit(dipped, LampKind::Head(0)), Some(def.dipped));
    assert_eq!(
        lit(lamps::Lit { head: 2, ..off }, LampKind::Head(1)),
        Some(def.main)
    );
    let broken = lamps::Lit {
        whole: [false, true],
        ..dipped
    };
    assert!(lit(broken, LampKind::Head(0)).is_none());
    assert!(lit(broken, LampKind::Head(1)).is_some());
    let tail = lit(lamps::Lit { tail: 1, ..off }, LampKind::Tail).unwrap();
    let brake = lit(lamps::Lit { tail: 2, ..off }, LampKind::Tail).unwrap();
    assert!(tail.colour.0 > tail.colour.1 * 10.0 && brake.brightness > tail.brightness);
    let left = lamps::Lit {
        turn: (true, false),
        ..off
    };
    assert_eq!(lit(left, LampKind::TurnLeft), Some(def.turn));
    assert!(lit(left, LampKind::TurnRight).is_none());
    assert!(def.turn.colour.1 > 0.3 && def.turn.colour.2 < 0.1, "amber");

    // In the game: the glows are there while `Cab.turn_lit` is, which
    // is what lights the lenses, and go out with it.
    let mut rig = Rig::new();
    rig.app
        .insert_resource(EyeAt(Some(Vec3::new(-3.0, 1.0, -20.0))));
    let flares = |rig: &mut Rig| {
        rig.app.update();
        rig.app.world().resource::<VehicleEffects>().flares.len()
    };
    assert_eq!(flares(&mut rig), 0);
    rig.cab().turn_lit = (true, false);
    assert_eq!(flares(&mut rig), 1, "the front one, from in front");
    rig.cab().turn_lit = (false, false);
    assert_eq!(flares(&mut rig), 0);
    rig.cab().head = 2;
    assert_eq!(flares(&mut rig), 2);
}

/// Beams: none in clear dry air; stronger with fog, with rain and with
/// dust hanging near the lamp.
#[test]
fn beams_show_only_in_thick_air() {
    let def = &block().beam;
    let air = clear();
    let lamp = (Vec3::new(0.5, 1.0, -1.8), Vec3::NEG_Z, Vec3::Y);
    assert_eq!(lamps::thickness(def, &air, 0.0), 0.0);
    assert!(lamps::cone(def, false, (0.0, 1.0, 1.0), lamp).is_none());
    let mut last = 0.0;
    for extinction in [0.001, 0.003, 0.006, 0.012] {
        let thick = lamps::thickness(def, &Air { extinction, ..air }, 0.0);
        assert!(thick > last, "fog {extinction}");
        last = thick;
    }
    let mut last = 0.0;
    for rain in [1.0, 4.0, 10.0, 20.0] {
        let thick = lamps::thickness(def, &Air { rain, ..air }, 0.0);
        assert!(thick > last, "rain {rain}");
        last = thick;
    }
    let mut last = 0.0;
    for dust in [6.0, 15.0, 40.0] {
        let thick = lamps::thickness(def, &air, dust);
        assert!(thick > last, "dust {dust}");
        last = thick;
    }
    let dipped = lamps::cone(def, false, (0.5, 1.0, 1.0), lamp).unwrap();
    let main = lamps::cone(def, true, (0.5, 1.0, 1.0), lamp).unwrap();
    assert!(
        dipped.way.y < main.way.y && main.way.y < 0.0,
        "dipped lower"
    );
    assert!(main.long > dipped.long && main.spread < dipped.spread);
    assert!(main.colour.x > dipped.colour.x);

    // A beam is its sides: brightest at the lamp, gone at its end, and
    // from the side fading to its edges.
    // From straight out to its side.
    let eye = dipped.from + Vec3::X * 20.0;
    let shows = |out: Vec3, along: f32| draw::side_shows(&dipped, dipped.from, out, along, eye);
    assert!(shows(Vec3::X, 0.0) > 0.9 && shows(Vec3::X, 1.0) == 0.0);
    assert!(
        shows(Vec3::Y, 0.0) < shows(Vec3::X, 0.0) * 0.3,
        "the edge, seen from the side"
    );
    let mut out = Buffers::default();
    let look = Eye {
        at: eye,
        right: Vec3::X,
        up: Vec3::Y,
    };
    draw::fill_cones(&[dipped, main], 14, &look, &mut out);
    assert_eq!(out.positions.len(), 2 * 14 * 4);

    // In the game: dust thrown up near the lamps shows the beams.
    let mut rig = Rig::new();
    rig.cab().head = 1;
    rig.frames(0.5);
    assert!(
        rig.app
            .world()
            .resource::<VehicleEffects>()
            .cones
            .is_empty()
    );
    let mut gear = rig.gear();
    gear.speed = 20.0;
    for wheel in &mut gear.wheels {
        wheel.surface = Some(Surface::Gravel);
        wheel.spin = 20.0 / 0.39;
        // Under the front of the jeep.
        wheel.point = Vec3::new(0.0, 0.0, -8.0);
    }
    rig.frames(2.0);
    assert_eq!(rig.app.world().resource::<VehicleEffects>().cones.len(), 2);
}

/// The windshield: it gets wetter in rain, faster in heavier rain; a
/// pass of the wipers empties the sectors the blades sweep and leaves
/// the corners wet; it fills again behind them.
#[test]
fn the_wipers_clear_what_they_sweep() {
    let def = jeep_def();
    let glass_def = &block().glass;
    let pane = &glass_def.panes[0];
    assert!(pane.wiped);
    let mut light = glass::Grid::default();
    let mut heavy = glass::Grid::default();
    for _ in 0..600 {
        glass::rain_on(glass_def, pane, &mut light, 2.0, FRAME);
        glass::rain_on(glass_def, pane, &mut heavy, 20.0, FRAME);
    }
    assert!(light.mean() > 0.05 && heavy.mean() > light.mean() * 3.0);
    for _ in 0..3000 {
        glass::rain_on(glass_def, pane, &mut heavy, 20.0, FRAME);
    }
    assert!((heavy.mean() - 1.0).abs() < 1e-4);

    // A sweep out, in sixty steps as the arms move.
    let arms = glass::arms(def, glass_def, 0);
    assert_eq!(arms.len(), 2);
    let mut grid = heavy.clone();
    for step in 0..60 {
        for arm in &arms {
            let at = |step: usize| arm.lies(step as f32 / 60.0);
            glass::wipe(
                glass_def,
                pane,
                &mut grid,
                arm.pivot,
                (at(step), at(step + 1)),
            );
        }
    }
    // Under each pivot, a blade's length down: clear. The two lower
    // corners and the middle of the lower edge: as wet as they were.
    let (w, h) = pane.half;
    for glass::Arm { pivot, .. } in &arms {
        for down in [0.1, 0.2, 0.3] {
            let place = Vec2::new(pivot.x, pivot.y - down);
            if place.y.abs() < h {
                assert_eq!(grid.at(pane, place), 0.0, "{place}");
            }
        }
    }
    for corner in [Vec2::new(-w, -h) * 0.97, Vec2::new(w, -h) * 0.97] {
        assert_eq!(grid.at(pane, corner), 1.0, "{corner}");
    }
    let swept = 1.0 - grid.mean();
    assert!((0.3..0.8).contains(&swept), "{swept} of the pane is swept");
    // The swept cells have been wiped once and show no drops; the
    // others show theirs.
    let mut quads = Vec::new();
    let owner = Entity::from_raw_u32(5).unwrap();
    glass::quads(glass_def, (pane, 0), &heavy, owner, 0.0, 10_000, &mut quads);
    let full = quads.len();
    quads.clear();
    glass::quads(glass_def, (pane, 0), &grid, owner, 0.0, 10_000, &mut quads);
    assert!(full > 1000, "{full}");
    let left = quads.len() as f32 / full as f32;
    assert!((left - (1.0 - swept)).abs() < 0.05, "{left}");
    // Never more than there is room for.
    quads.clear();
    glass::quads(glass_def, (pane, 0), &heavy, owner, 0.0, 100, &mut quads);
    assert_eq!(quads.len(), 100);
    // It fills again behind the blades.
    for _ in 0..300 {
        glass::rain_on(glass_def, pane, &mut grid, 20.0, FRAME);
    }
    let under = Vec2::new(arms[0].pivot.x, arms[0].pivot.y - 0.2);
    assert!(grid.at(pane, under) > 0.2);
    // And dries when the rain stops.
    for _ in 0..(glass_def.dry_s / FRAME) as usize + 60 {
        glass::rain_on(glass_def, pane, &mut grid, 0.0, FRAME);
    }
    assert_eq!(grid.mean(), 0.0);

    // At speed the drops on the windshield are drawn out upward.
    let tall = |speed: f32| {
        let mut quads = Vec::new();
        glass::quads(
            &crate::vehicle::definition::effects::GlassDef {
                film_alpha: 0.0,
                ..glass_def.clone()
            },
            (pane, 0),
            &heavy,
            owner,
            speed,
            10,
            &mut quads,
        );
        quads[0].up.length() / quads[0].right.length()
    };
    assert!((tall(5.0) - 1.0).abs() < 1e-4);
    assert!(tall(25.0) > 2.0);

    // In the game: wipers off in heavy rain the whole windshield is
    // wet; with them on the swept part is clear and the rest wet.
    let mut rig = Rig::new();
    rig.air(|air| air.rain = 30.0);
    rig.frames(20.0);
    let wet = |rig: &Rig| {
        rig.app
            .world()
            .get::<EffectsState>(rig.jeep)
            .expect("its state")
            .glass
            .panes[0]
            .clone()
    };
    assert!(wet(&rig).mean() > 0.95);
    for frame in 0..160 {
        // 45 sweeps a minute: there and back in 80 frames.
        let phase = (frame % 80) as f32 / 40.0;
        rig.cab().wiper_sweep = if phase <= 1.0 { phase } else { 2.0 - phase };
        rig.app.update();
    }
    let after = wet(&rig);
    assert!(after.at(pane, under) < 0.25);
    assert!(after.at(pane, Vec2::new(-w, -h) * 0.97) > 0.95);
    let drops = rig.app.world().resource::<VehicleEffects>().glass.len();
    assert!(drops > 500, "{drops}");
}

/// The hull gets wet and keeps the rain off the cab; the cab's inside
/// and the lenses stay dry.
#[test]
fn the_hull_gets_wet_and_covers_the_cab() {
    let wet = &block().wet;
    let (body, covers) = wet::role(wet, "UAZ / Body");
    assert!(body.is_some_and(|porosity| porosity < 0.1) && covers);
    let (canvas, covers) = wet::role(wet, "UAZ / Canvas");
    assert!(canvas.is_some_and(|porosity| porosity > 0.2) && covers);
    for dry in [
        "UAZ / Interior",
        "UAZ / Headlamps",
        "UAZ / Tail lamps",
        "UAZ / Indicators",
    ] {
        assert_eq!(wet::role(wet, dry), (None, false), "{dry}");
    }
}

/// What drifts into the cab the eye is in is not drawn.
#[test]
fn nothing_is_drawn_inside_the_cab() {
    let mut rig = Rig::new();
    let cabin = &jeep_def().audio.as_ref().expect("the jeep's cab").cabin;
    let seat = (Vec3::from(cabin.min) + Vec3::from(cabin.max)) * 0.5;
    rig.run();
    rig.wear().steam = 1.0;
    let puff = |at: Vec3| crate::effects::pool::Particle {
        at,
        life: 10.0,
        ..default()
    };
    let add = |rig: &mut Rig| {
        let mut effects = rig.app.world_mut().resource_mut::<VehicleEffects>();
        effects.dust.add(puff(seat + Vec3::X * 0.2));
        effects.dust.add(puff(Vec3::new(0.0, 1.0, 6.0)));
    };
    let inside = |rig: &Rig| {
        let own = |at: Vec3| {
            at.cmpge(Vec3::from(cabin.min)).all() && at.cmple(Vec3::from(cabin.max)).all()
        };
        let effects = rig.app.world().resource::<VehicleEffects>();
        (
            effects
                .dust
                .live()
                .iter()
                .filter(|quad| own(quad.at))
                .count(),
            effects.dust.live().len(),
        )
    };
    // From outside it is all drawn.
    add(&mut rig);
    rig.app.update();
    assert_eq!(inside(&rig).0, 1);
    // From the seat, what is in the cab is gone and the rest is there.
    rig.app.insert_resource(EyeAt(Some(seat)));
    rig.frames(1.0);
    let (within, all) = inside(&rig);
    assert_eq!(within, 0);
    assert!(all > 10);
}

/// The data holds together: the pools' sizes, a block for the jeep with
/// every lamp it has, and a list of strengths for the page.
#[test]
fn the_data_is_whole() {
    let tuning = Tuning::from_repository();
    assert!(tuning.limits.dust >= 1024 && tuning.limits.lights >= 1);
    let def: &VehicleDef = jeep_def();
    let block = block();
    let count =
        |kind: fn(&LampKind) -> bool| block.lamps.iter().filter(|lamp| kind(&lamp.kind)).count();
    assert_eq!(count(|kind| matches!(kind, LampKind::Head(_))), 2);
    assert_eq!(count(|kind| *kind == LampKind::Tail), 2);
    assert_eq!(count(|kind| *kind == LampKind::TurnLeft), 2);
    assert_eq!(count(|kind| *kind == LampKind::TurnRight), 2);
    // The headlamps' lenses are where the lamps' lights are.
    let head = EffectsDef::point(def, &block.lamps[0].at);
    assert!(head.z < -1.7 && head.x < 0.0, "{head}");
    // The pipe's end is behind the rear axle, low, on the left.
    let pipe = EffectsDef::point(def, &block.exhaust.pipe);
    assert!(pipe.z > 1.8 && pipe.y < 0.6 && pipe.x < 0.0);
    assert!(crate::vehicle::debug::effects::strengths(block).len() > 20);
    // A vehicle without the block has none: the wreck.
    assert!(crate::vehicle::tests::wreck_def().effects.is_none());
    assert_eq!(Kind::ALL.len(), Kind::COUNT);
    for (index, kind) in Kind::ALL.into_iter().enumerate() {
        assert_eq!(kind.index(), index);
    }
}

/// Five jeeps at speed on dry gravel at night in rain and fog with
/// everything on, for twenty seconds: nothing ever holds more than its
/// count. And what it costs, printed for the record: one jeep, five,
/// and the pools at their limits.
#[test]
fn the_pools_never_exceed_their_counts() {
    use std::time::Instant;
    let busy = |rig: &mut Rig, vehicles: &[Entity]| {
        rig.air(|air| {
            air.rain = 12.0;
            air.extinction = 0.004;
            air.wind = Vec3::X * 3.0;
        });
        for &vehicle in vehicles {
            let world = rig.app.world_mut();
            let at = world.get::<GlobalTransform>(vehicle).unwrap().translation();
            let mut engine = world.get_mut::<EngineState>(vehicle).unwrap();
            engine.running = true;
            engine.rpm = 3200.0;
            engine.load = 0.7;
            engine.temperature = 20.0;
            let mut wear = world.get_mut::<WearState>(vehicle).unwrap();
            wear.smoke = 0.8;
            wear.steam = 1.0;
            wear.oil_leak = true;
            let mut cab = world.get_mut::<Cab>(vehicle).unwrap();
            cab.head = 2;
            cab.tail = 2;
            cab.turn_lit = (true, true);
            let mut gear = world.get_mut::<RunningGear>(vehicle).unwrap();
            gear.speed = 22.0;
            for (index, wheel) in gear.wheels.iter_mut().enumerate() {
                wheel.surface = Some(Surface::Gravel);
                wheel.spin = 30.0 / 0.39;
                wheel.point = at + Vec3::new(index as f32 * 0.5, 0.0, 0.0);
            }
        }
    };
    let measure = |rig: &mut Rig, frames: usize| {
        let mut most = (0, 0);
        let from = Instant::now();
        for frame in 0..frames {
            if frame % 30 == 0 {
                let vehicle = rig.jeep;
                rig.app.world_mut().write_message(Backfire { vehicle });
            }
            rig.app.update();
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
        (from.elapsed().as_secs_f64() / frames as f64 * 1e3, most)
    };
    let idle = {
        let mut rig = Rig::new();
        measure(&mut rig, 600).0
    };
    let mut rig = Rig::new();
    let one = [rig.jeep];
    busy(&mut rig, &one);
    let (one_ms, one_most) = measure(&mut rig, 1200);
    let mut all = vec![rig.jeep];
    for index in 1..5 {
        all.push(spawn(
            &mut rig.app,
            "uaz469",
            Vec3::new(index as f32 * 8.0, 0.0, 0.0),
        ));
    }
    rig.frames(0.1);
    busy(&mut rig, &all);
    let (five_ms, five_most) = measure(&mut rig, 1200);
    println!(
        "vehicle effects, logic for a frame (the app's own {idle:.4} ms taken off): one jeep \
         {:.4} ms, {} pooled quads, {} others; five jeeps {:.4} ms, {} pooled quads, {} others",
        one_ms - idle,
        one_most.0,
        one_most.1,
        five_ms - idle,
        five_most.0,
        five_most.1,
    );

    // The pools at their limits: a frame's step and meshes.
    let tuning = Tuning::from_repository();
    let mut effects = pools(&tuning);
    let fill = |pool: &mut Pool| {
        for index in 0..pool.most() {
            pool.add(crate::effects::pool::Particle {
                at: Vec3::new(index as f32 * 0.01, 1.0, -5.0),
                life: 1e6,
                drag: 1.0,
                wind: 1.0,
                ..default()
            });
        }
    };
    fill(&mut effects.glow);
    fill(&mut effects.dust);
    let eye = Eye {
        at: Vec3::new(0.0, 1.6, 0.0),
        right: Vec3::X,
        up: Vec3::Y,
    };
    let mut out = Buffers::default();
    let glass_def = &block().glass;
    let mut drops = Vec::new();
    let full = glass::Grid {
        wet: vec![1.0; glass::COLS * glass::ROWS],
        ..default()
    };
    let owner = Entity::from_raw_u32(9).unwrap();
    let from = Instant::now();
    let frames = 200;
    for _ in 0..frames {
        effects.glow.step(FRAME, Vec3::X);
        effects.dust.step(FRAME, Vec3::X);
        crate::effects::draw::fill(&effects.glow, &eye, |_| None, false, &mut out);
        crate::effects::draw::fill(&effects.dust, &eye, |_| None, true, &mut out);
        drops.clear();
        for (number, pane) in glass_def.panes.iter().enumerate() {
            let room = tuning.limits.drops - drops.len();
            glass::quads(
                glass_def,
                (pane, number),
                &full,
                owner,
                20.0,
                room,
                &mut drops,
            );
        }
        out.clear();
        draw::fill_glass(&drops, |_| Some(GlobalTransform::IDENTITY), &mut out);
    }
    let limits_ms = from.elapsed().as_secs_f64() / f64::from(frames) * 1e3;
    println!(
        "vehicle effects, pools at their limits ({} added, {} lit, {} on glass): a frame's step \
         and meshes {limits_ms:.4} ms",
        tuning.limits.glow,
        tuning.limits.dust,
        drops.len(),
    );
}
