/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The dashboard and the driver's controls, as far as they show what the
//! powertrain is doing (handoff V3): five needles, two lamps, the gear
//! lever, the two transfer levers, the handbrake and the pedals. All of
//! it is read from [`EngineState`] and the controls and written to the
//! vehicle's pose, so every detail level that has the parts shows them.
//!
//! Needles are damped, and dead with the key off. Each needle's sweep and
//! each lever's positions are stored in the data file (`chassis.dash`) and
//! can be found in the panel: [`DashTest`] holds every needle at one end
//! of its dial or the middle to compare with the marks, or leaves the
//! parts alone to be posed by hand.

use bevy::{gltf::GltfMaterialName, prelude::*};

use crate::character::materials::BoundTextures;

use super::{
    Cab, EngineState, Vehicle, VehicleControls, VehiclePose,
    definition::{
        Definitions, VehicleDef,
        powertrain::{Dash, Lamp, Needle, Throw},
    },
    lod::{LevelRig, LevelSystems, VehicleLevel},
};

/// A part is turned only for a change of more than this, degrees: a
/// needle that has settled leaves the pose alone.
const FINE: f32 = 0.02;

/// What the dashboard shows, for finding the sweeps and the levers'
/// positions.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub enum DashTest {
    /// What the engine is doing.
    #[default]
    Live,
    /// Every needle at this share of its dial, 0 (the low mark) to 1 (the
    /// high one), whatever the engine does.
    At(f32),
    /// Nothing: the parts stay where the panel poses them.
    Free,
}

/// The definition's parts that are the dashboard's, by their index.
#[derive(Clone, Debug, PartialEq)]
pub struct DashRig {
    /// Speed, amperes, oil, temperature, fuel.
    pub needles: [usize; 5],
    /// The gear lever's two parts: fore and aft, across.
    pub gear: (usize, usize),
    /// Front axle, range, handbrake.
    pub levers: [usize; 3],
    /// Clutch, brake, throttle.
    pub pedals: [usize; 3],
    /// The rev counter.
    pub tacho: Option<usize>,
    /// The needles that are held at one angle.
    pub fixed: Vec<(usize, f32)>,
}

impl DashRig {
    /// Finds the dashboard's parts in a definition, or says which is
    /// missing.
    pub fn find(def: &VehicleDef, dash: &Dash) -> Result<Self, String> {
        let part = |name: &str| {
            def.parts
                .iter()
                .position(|part| part.node == name)
                .ok_or_else(|| format!("the dashboard names {name}, which is not a part"))
        };
        let lever = part(&dash.gear.part)?;
        let across = def
            .parts
            .iter()
            .enumerate()
            .skip(lever + 1)
            .find(|(_, part)| part.node == dash.gear.part)
            .map(|(at, _)| at)
            .ok_or_else(|| format!("{} must be two parts: it leans two ways", dash.gear.part))?;
        Ok(Self {
            needles: [
                part(&dash.speed.part)?,
                part(&dash.amp.part)?,
                part(&dash.oil.part)?,
                part(&dash.temp.part)?,
                part(&dash.fuel.part)?,
            ],
            gear: (lever, across),
            levers: [
                part(&dash.transfer_front.part)?,
                part(&dash.transfer_range.part)?,
                part(&dash.handbrake.part)?,
            ],
            pedals: [
                part(&dash.pedal_clutch.part)?,
                part(&dash.pedal_brake.part)?,
                part(&dash.pedal_throttle.part)?,
            ],
            tacho: match &dash.tacho {
                Some(tacho) => Some(part(&tacho.part)?),
                None => None,
            },
            fixed: dash
                .fixed
                .iter()
                .map(|(name, angle)| Ok((part(name)?, *angle)))
                .collect::<Result<_, String>>()?,
        })
    }
}

/// What the dashboard shows now: the needles' readings and the levers'
/// angles, each on its way to where it should be.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct DashShown {
    needles: [f32; 5],
    /// The rev counter's reading, rpm.
    tacho: f32,
    /// Gear fore and aft, gear across, front axle, range, handbrake.
    levers: [f32; 5],
    /// Not yet shown once: the first frame goes straight to its place.
    settled: bool,
}

/// The needles of a dashboard, in [`DashRig`]'s order.
pub fn needles(dash: &Dash) -> [&Needle; 5] {
    [&dash.speed, &dash.amp, &dash.oil, &dash.temp, &dash.fuel]
}

/// What each needle should read: the engine's state with the key on, the
/// bottom of the dial with it off (the ammeter rests in its middle).
pub fn readings(dash: &Dash, state: &EngineState, tank_l: f32) -> [f32; 5] {
    if !state.ignition {
        return [0.0, 0.0, dash.oil.low, dash.temp.low, dash.fuel.low];
    }
    [
        state.speed.abs() * 3.6,
        state.amps,
        state.oil_pressure,
        state.temperature,
        state.fuel[state.tank.min(1)] / tank_l,
    ]
}

/// The lenses of one level's lamps: the mesh, its material unlit and lit.
#[derive(Component, Debug, Default)]
struct Lamps(Vec<Lens>);

#[derive(Debug)]
struct Lens {
    mesh: Entity,
    /// Which lamp: 0 the oil lamp, 1 high beam.
    lamp: usize,
    dark: Handle<StandardMaterial>,
    lit: Handle<StandardMaterial>,
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<DashTest>().add_systems(
        Update,
        (
            show.before(LevelSystems),
            (find_lenses, light_lamps).chain().after(LevelSystems),
        ),
    );
}

fn towards(shown: &mut f32, wanted: f32, dt: f32, time: f32) {
    *shown += (wanted - *shown) * (1.0 - (-dt / time.max(1e-3)).exp());
}

fn throw(lever: &Throw, share: f32) -> f32 {
    lever.off + (lever.on - lever.off) * share
}

type Shown<'a> = (
    &'a Vehicle,
    &'a EngineState,
    &'a VehicleControls,
    &'a mut DashShown,
    &'a mut VehiclePose,
    Option<&'a Cab>,
);

fn show(time: Res<Time>, defs: Res<Definitions>, test: Res<DashTest>, mut vehicles: Query<Shown>) {
    let dt = time.delta_secs();
    if *test == DashTest::Free {
        return;
    }
    for (vehicle, state, controls, mut shown, mut pose, cab) in &mut vehicles {
        let def = defs.get(vehicle.def);
        let (Some(chassis), Some(rig)) = (&def.chassis, &def.rig.dash) else {
            continue;
        };
        let dash = &chassis.dash;
        let dials = needles(dash);
        let wanted = match *test {
            DashTest::At(share) => dials.map(|dial| dial.low + (dial.high - dial.low) * share),
            _ => readings(dash, state, chassis.powertrain.fuel.tank_l),
        };
        // The lever is where the hand holds it while the shifter has it
        // (handoff V5), and otherwise where the gear that is in puts it.
        let held = cab.and_then(|cab| cab.knob);
        let lean = held.unwrap_or_else(|| dash.gear.pose(state.gear));
        let levers = [
            lean.fore,
            lean.across,
            throw(&dash.transfer_front, f32::from(state.four_wheel_drive)),
            throw(&dash.transfer_range, f32::from(state.low_range)),
            throw(&dash.handbrake, f32::from(controls.handbrake)),
        ];
        let revs = match (&dash.tacho, *test) {
            (Some(tacho), DashTest::At(share)) => tacho.low + (tacho.high - tacho.low) * share,
            (Some(_), _) if state.ignition => state.rpm,
            _ => 0.0,
        };
        let mut next = shown.clone();
        if !next.settled || *test != DashTest::Live {
            next.tacho = revs;
            next.needles = wanted;
            next.levers = levers;
            next.settled = true;
        } else {
            for (needle, wanted) in next.needles.iter_mut().zip(wanted) {
                towards(needle, wanted, dt, dash.needle_time);
            }
            towards(&mut next.tacho, revs, dt, dash.needle_time);
            for (lever, wanted) in next.levers.iter_mut().zip(levers) {
                towards(lever, wanted, dt, dash.lever_time);
            }
            if held.is_some() {
                next.levers[0] = levers[0];
                next.levers[1] = levers[1];
            }
        }
        if *shown != next {
            *shown = next;
        }
        let pedals = [
            throw(&dash.pedal_clutch, 1.0 - state.clutch),
            throw(&dash.pedal_brake, controls.brake.clamp(0.0, 1.0)),
            throw(&dash.pedal_throttle, controls.throttle.clamp(0.0, 1.0)),
        ];
        let angles = rig
            .needles
            .iter()
            .zip(dials)
            .zip(shown.needles)
            .map(|((&part, dial), reading)| (part, dial.angle(reading)))
            .chain([(rig.gear.0, shown.levers[0]), (rig.gear.1, shown.levers[1])])
            .chain(
                rig.levers
                    .iter()
                    .copied()
                    .zip(shown.levers[2..].iter().copied()),
            )
            .chain(rig.pedals.iter().copied().zip(pedals))
            .chain(
                rig.tacho
                    .zip(dash.tacho.as_ref())
                    .map(|(part, tacho)| (part, tacho.angle(shown.tacho))),
            )
            .chain(rig.fixed.iter().copied());
        for (part, angle) in angles {
            if (pose.parts[part] - angle).abs() > FINE {
                pose.set_part(def, part, angle);
            }
        }
    }
}

/// A level whose maps are bound and whose lenses have not been looked for.
type NewLevel = (With<VehicleLevel>, With<BoundTextures>, Without<Lamps>);

/// Finds the lamps' lenses in a level that has just arrived with its maps
/// bound, and makes each a lit copy of its material.
fn find_lenses(
    mut commands: Commands,
    defs: Res<Definitions>,
    vehicles: Query<&Vehicle>,
    levels: Query<(Entity, &ChildOf, &LevelRig), NewLevel>,
    children: Query<&Children>,
    named: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (holder, parent, rig) in &levels {
        let mut lenses = Vec::new();
        let dash = vehicles
            .get(parent.parent())
            .ok()
            .and_then(|vehicle| defs.get(vehicle.def).chassis.as_ref())
            .map(|chassis| &chassis.dash);
        let lamps: [Option<&Lamp>; 2] = [
            dash.and_then(|dash| dash.oil_lamp.as_ref()),
            dash.and_then(|dash| dash.high_beam.as_ref()),
        ];
        for (lamp, wanted) in lamps.into_iter().enumerate() {
            let Some(wanted) = wanted else {
                continue;
            };
            // A coarser level may not have the node.
            let Some(&node) = rig.nodes.get(&wanted.node) else {
                continue;
            };
            for mesh in children.iter_descendants(node) {
                let Ok((name, material)) = named.get(mesh) else {
                    continue;
                };
                if name.0 != wanted.material {
                    continue;
                }
                let Some(dark) = materials.get(&material.0).cloned() else {
                    continue;
                };
                let (red, green, blue) = wanted.glow;
                let lit = materials.add(StandardMaterial {
                    emissive: LinearRgba::rgb(red, green, blue),
                    emissive_texture: None,
                    ..dark
                });
                lenses.push(Lens {
                    mesh,
                    lamp,
                    dark: material.0.clone(),
                    lit,
                });
            }
        }
        commands.entity(holder).insert(Lamps(lenses));
    }
}

fn light_lamps(
    defs: Res<Definitions>,
    vehicles: Query<(&Vehicle, &EngineState)>,
    levels: Query<(&ChildOf, &Lamps)>,
    mut meshes: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    for (parent, lamps) in &levels {
        let Ok((vehicle, state)) = vehicles.get(parent.parent()) else {
            continue;
        };
        let Some(chassis) = &defs.get(vehicle.def).chassis else {
            continue;
        };
        let lit = [
            state.ignition && state.oil_pressure < chassis.dash.oil_lamp_below,
            state.high_beam,
        ];
        for lens in &lamps.0 {
            let Ok(mut material) = meshes.get_mut(lens.mesh) else {
                continue;
            };
            let wanted = if lit[lens.lamp] {
                &lens.lit
            } else {
                &lens.dark
            };
            if material.0 != *wanted {
                material.0 = wanted.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uaz() -> VehicleDef {
        let defs = Definitions::load();
        defs.get(defs.find("uaz469").unwrap()).clone()
    }

    /// Every needle against its true value at three points: the two ends
    /// of its dial and the middle, and held at the ends beyond them.
    #[test]
    fn needles_point_at_their_readings() {
        let def = uaz();
        let dash = &def.chassis.as_ref().unwrap().dash;
        for needle in needles(dash) {
            let middle = 0.5 * (needle.low + needle.high);
            let near = |angle: f32, wanted: f32| {
                assert!((angle - wanted).abs() < 1e-3, "{}: {angle}", needle.part);
            };
            near(needle.angle(needle.low), needle.low_angle);
            near(needle.angle(needle.high), needle.high_angle);
            assert!(
                (needle.angle(middle) - 0.5 * (needle.low_angle + needle.high_angle)).abs() < 1e-3
            );
            let span = needle.high - needle.low;
            near(needle.angle(needle.low - span), needle.low_angle);
            near(needle.angle(needle.high + span), needle.high_angle);
        }
        // 60 km/h is half way round the speedometer's 240 degrees.
        assert!((dash.speed.angle(60.0) - 0.5 * dash.speed.high_angle).abs() < 1e-3);
    }

    /// With the key off every needle is at the bottom of its dial; with
    /// it on they read the engine.
    #[test]
    fn needles_are_dead_with_the_key_off() {
        let def = uaz();
        let chassis = def.chassis.as_ref().unwrap();
        let mut state = EngineState {
            speed: 10.0,
            amps: 12.0,
            oil_pressure: 3.0,
            temperature: 85.0,
            fuel: [39.0, 19.5],
            tank: 1,
            ..Default::default()
        };
        let off = readings(&chassis.dash, &state, 39.0);
        assert_eq!(off, [0.0, 0.0, 0.0, 40.0, 0.0]);
        state.ignition = true;
        let on = readings(&chassis.dash, &state, 39.0);
        assert_eq!(on, [36.0, 12.0, 3.0, 85.0, 0.5]);
    }

    /// The dashboard's parts are all in the definition, the gear lever
    /// twice, and every stored pose is inside its part's travel.
    #[test]
    fn the_dashboards_parts_are_in_the_definition() {
        let def = uaz();
        let dash = &def.chassis.as_ref().unwrap().dash;
        let rig = def.rig.dash.expect("the UAZ has a dashboard");
        assert_ne!(rig.gear.0, rig.gear.1);
        let inside = |part: usize, angle: f32| {
            let (low, high) = def.parts[part].range;
            assert!(
                (low..=high).contains(&angle),
                "{}: {angle} is outside {low} to {high}",
                def.parts[part].node
            );
        };
        for (&part, needle) in rig.needles.iter().zip(needles(dash)) {
            inside(part, needle.low_angle);
            inside(part, needle.high_angle);
        }
        for gear in crate::vehicle::definition::powertrain::Gearbox::of_lever(&dash.gear) {
            let lean = dash.gear.pose(gear);
            inside(rig.gear.0, lean.fore);
            inside(rig.gear.1, lean.across);
        }
        let throws = [&dash.transfer_front, &dash.transfer_range, &dash.handbrake];
        for (&part, lever) in rig.levers.iter().zip(throws) {
            inside(part, lever.off);
            inside(part, lever.on);
        }
        let pedals = [&dash.pedal_clutch, &dash.pedal_brake, &dash.pedal_throttle];
        for (&part, pedal) in rig.pedals.iter().zip(pedals) {
            inside(part, pedal.off);
            inside(part, pedal.on);
        }
    }
}
