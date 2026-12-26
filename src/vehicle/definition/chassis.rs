/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The running gear of a vehicle as its data file has it (`chassis`):
//! suspension, axles, steering, brakes, drag, tyres, and from handoff V3
//! the powertrain and the dashboard (`super::powertrain`). Every number
//! the vehicle panel can tune is listed in [`tunables`], and `save` writes
//! them back to the file.

use serde::Deserialize;

use crate::world::terrain::Surface;

use super::{
    controls::Controls,
    powertrain::{Dash, Powertrain},
};
use crate::vehicle::powertrain::line::Beside;

/// The springs and dampers, the same at every wheel but for the spring
/// rate, which each axle sets by its frequency.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Suspension {
    /// How far a wheel rises from where it rests, metres.
    pub travel_up: f32,
    /// How far it drops.
    pub travel_down: f32,
    /// Damping ratios, of the body's bounce on that wheel's spring.
    pub damping_bump: f32,
    pub damping_rebound: f32,
    /// The bump stop works over this much of the end of the upward travel.
    pub bump_stop_length: f32,
    /// Its rate when fully squeezed, as a multiple of the spring's.
    pub bump_stop_rate: f32,
    /// The share of its force it gives back as it opens again: rubber
    /// keeps most of what it took.
    pub bump_stop_return: f32,
    /// The rubbing of the leaves on each other, as a share of the weight
    /// resting on the spring: it works against any movement.
    pub leaf_friction: f32,
}

/// Whether an axle is driven.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Driven {
    Always,
    /// Only with the front drive engaged.
    Selectable,
    /// Always, through an open centre differential that sends it this
    /// share of the torque and that the driver can lock: the lever that
    /// engages a `Selectable` axle locks it (handoff VT1).
    Centre(f32),
    Never,
}

/// Two axles on balance beams (handoff VT1): on each side a beam pivoted
/// on the frame carries one wheel at each end, so the two wheels share
/// that side's load equally and one rises as the other falls. The spring
/// is the pivot's: its rate, track, anti-roll bar and roll centre are
/// those of the first of the two axles.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Bogie {
    /// Indices into the chassis's axles, the one ahead first.
    pub axles: (usize, usize),
    /// The beams' nodes, left and right: each turns about its own X as
    /// its side's wheels stand apart.
    pub beams: (String, String),
    /// From the pivot to either axle, metres.
    pub arm: f32,
    /// Nodes that stay pointed at a place on another as the axles move:
    /// the rods and shafts between frame and axles.
    #[serde(default)]
    pub links: Vec<Link>,
}

/// A node kept pointed at a point of another node.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Link {
    pub node: String,
    /// The node it points at, and the point in that node's frame.
    pub at: String,
    #[serde(default)]
    pub point: (f32, f32, f32),
}

/// A rigid axle: two of the definition's wheels on one beam.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Axle {
    /// The node that rises and tilts with the two wheels.
    pub node: String,
    /// Indices into the definition's wheels.
    pub left: usize,
    pub right: usize,
    /// Of the body's bounce on this axle's springs; sets their rate.
    pub frequency_hz: f32,
    /// Anti-roll bar: newtons moved from one wheel to the other for each
    /// metre one stands higher than the other.
    pub anti_roll: f32,
    /// Distance between the two springs, metres. Leaf springs sit inboard
    /// of the wheels, so the axle resists roll less than it resists bounce.
    pub spring_track: f32,
    /// Height above the ground at which the axle hands side force to the
    /// body, metres. Side force below it tilts the body; the rest goes
    /// straight into the outer wheel.
    pub roll_centre: f32,
    /// How much less this axle's wheels rise than `Suspension::travel_up`
    /// before they meet their bump stops, metres.
    #[serde(default)]
    pub bump_cut: f32,
    /// The most one wheel may stand above the other, metres, before the
    /// axle meets a stop and the body has to roll with it. Zero: no stop.
    #[serde(default)]
    pub roll_limit: f32,
    pub steered: bool,
    pub driven: Driven,
    /// What this axle's tyres make of the ground's side grip (handoff
    /// V6b): multiples of the surface's stiffness against slip angle and
    /// of its peak and sliding grip. An axle with more of both than the
    /// other reaches its peak at the same slip angle and holds more
    /// there, so the other lets go first.
    #[serde(default = "one")]
    pub side_stiffness: f32,
    #[serde(default = "one")]
    pub side_peak: f32,
}

fn one() -> f32 {
    1.0
}

impl Axle {
    /// The ground's grip as this axle's tyres have it.
    pub fn grip(&self, ground: &Grip) -> Grip {
        let mut grip = *ground;
        grip.lat.stiffness *= self.side_stiffness;
        grip.lat.peak *= self.side_peak;
        grip.lat.sliding *= self.side_peak;
        grip
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Steering {
    /// Lock of the inner wheel, degrees; the outer follows Ackermann.
    pub max_angle: f32,
    /// Seconds from lock to lock at a standstill.
    pub lock_time: f32,
    /// The speed (m/s) at which the wheel turns half as fast.
    pub slow_speed: f32,
    /// Turns of the steering wheel from lock to lock.
    pub wheel_turns: f32,
    /// The part that is the steering wheel.
    pub wheel_part: String,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Brakes {
    /// The deceleration all four brakes can hold with full pedal, in g.
    pub peak_g: f32,
    /// The share of it at the front axle.
    pub front_bias: f32,
    /// What the handbrake can hold, N m at the transfer case's output
    /// shaft: the final drive multiplies it at the crown wheel. It is a
    /// drum on the output to the axle that is always driven, so it reaches
    /// the other axle only with that one engaged. A torque, whatever the
    /// vehicle weighs with what is in it.
    pub handbrake_nm: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Aero {
    pub drag_coefficient: f32,
    /// Square metres.
    pub frontal_area: f32,
}

/// Grip against slip in one direction: rises at `stiffness` (per unit of
/// slip ratio, or per radian of slip angle) to `peak`, then falls to
/// `sliding`.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Curve {
    pub stiffness: f32,
    pub peak: f32,
    pub sliding: f32,
}

/// A tyre on one kind of ground.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub long: Curve,
    pub lat: Curve,
    /// Rolling resistance, as a share of the load.
    pub rolling: f32,
    /// Grip when soaked, as a share of dry.
    pub wet_grip: f32,
    /// Rolling resistance added when soaked.
    pub wet_rolling: f32,
    /// How far a wheel at its resting load sinks in, metres.
    pub sink: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Tyres {
    /// Of one wheel with its drum and half shaft, kg m².
    pub wheel_inertia: f32,
    /// Grip lost for each resting load carried beyond the first.
    pub load_sensitivity: f32,
    /// Grip has fallen to sliding at this many times the slip of the peak.
    pub falloff: f32,
    /// The most a wheel's forward slip counts against its side grip, in
    /// slips of the forward peak: a wheel spinning or locked past this
    /// keeps the side grip it has here (`dynamics::tyre::combined`).
    pub spin_counts: f32,
    /// Below about this speed (m/s) the tyre holds instead of slipping.
    pub low_speed: f32,
    /// A wheel that is not fitted leaves the corner on its brake drum.
    pub drum_radius: f32,
    /// Grip of the drum, as a share of the tyre's.
    pub drum_grip: f32,
    /// Rolling resistance added at a full `sink`.
    pub sink_resistance: f32,
    pub tarmac: Grip,
    pub gravel: Grip,
    pub grass: Grip,
    pub mud: Grip,
    pub sand: Grip,
    pub snow: Grip,
}

impl Tyres {
    pub fn grip(&self, surface: Surface) -> &Grip {
        match surface {
            Surface::Tarmac => &self.tarmac,
            Surface::Gravel => &self.gravel,
            Surface::Grass => &self.grass,
            Surface::Mud => &self.mud,
            Surface::Sand => &self.sand,
            Surface::Snow => &self.snow,
            // A wheel in water rolls on the bed, and is told the bed; if
            // it is ever told water, that is a soft one.
            Surface::Water => &self.mud,
        }
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Chassis {
    pub suspension: Suspension,
    /// Front first: two or more, the first of them steered.
    pub axles: Vec<Axle>,
    /// A pair of them on balance beams.
    #[serde(default)]
    pub bogie: Option<Bogie>,
    pub steering: Steering,
    pub brakes: Brakes,
    pub aero: Aero,
    pub tyres: Tyres,
    pub powertrain: Powertrain,
    pub dash: Dash,
    pub controls: Controls,
}

/// One number of a chassis that the panel can change.
pub struct Tunable {
    pub group: &'static str,
    pub label: &'static str,
    /// What one press changes it by.
    pub step: f32,
    /// Where it is in the data file under `chassis`: keys from the outside
    /// in, an indexed key (`axles[1]`) meaning that entry of a list.
    pub path: &'static str,
    pub read: fn(&Chassis) -> f32,
    pub field: fn(&mut Chassis) -> &mut f32,
}

macro_rules! tune {
    ($group:expr, $label:expr, $step:expr, $($path:tt)+) => {
        Tunable {
            group: $group,
            label: $label,
            step: $step,
            path: stringify!($($path)+),
            read: |chassis| chassis.$($path)+,
            field: |chassis| &mut chassis.$($path)+,
        }
    };
}

macro_rules! surface {
    ($list:ident, $group:expr, $name:ident) => {
        $list.extend([
            tune!($group, "long stiffness", 0.25, tyres.$name.long.stiffness),
            tune!($group, "long peak", 0.01, tyres.$name.long.peak),
            tune!($group, "long sliding", 0.01, tyres.$name.long.sliding),
            tune!($group, "side stiffness", 0.25, tyres.$name.lat.stiffness),
            tune!($group, "side peak", 0.01, tyres.$name.lat.peak),
            tune!($group, "side sliding", 0.01, tyres.$name.lat.sliding),
            tune!($group, "rolling resistance", 0.001, tyres.$name.rolling),
            tune!($group, "grip when soaked", 0.01, tyres.$name.wet_grip),
            tune!(
                $group,
                "rolling added soaked",
                0.005,
                tyres.$name.wet_rolling
            ),
            tune!($group, "sink (m)", 0.005, tyres.$name.sink),
        ]);
    };
}

/// What the panel calls an axle: by its place among them.
pub fn axle_group(axles: usize, at: usize) -> &'static str {
    match (axles, at) {
        (_, 0) => "front axle",
        (2, _) => "rear axle",
        (3, 1) => "middle axle",
        (3, _) => "rear axle",
        (_, 1) => "second axle",
        (_, 2) => "third axle",
        _ => "last axle",
    }
}

/// An axle's numbers. Those behind the first also have their own stops.
macro_rules! axle {
    ($list:ident, $chassis:ident, $at:literal) => {
        if $chassis.axles.len() > $at {
            let group = axle_group($chassis.axles.len(), $at);
            $list.extend([
                tune!(group, "frequency (Hz)", 0.05, axles[$at].frequency_hz),
                tune!(group, "anti-roll (N/m)", 500.0, axles[$at].anti_roll),
                tune!(group, "spring track (m)", 0.02, axles[$at].spring_track),
                tune!(group, "roll centre (m)", 0.01, axles[$at].roll_centre),
            ]);
            if $at > 0 {
                $list.extend([
                    tune!(group, "bump cut (m)", 0.005, axles[$at].bump_cut),
                    tune!(group, "roll limit (m)", 0.005, axles[$at].roll_limit),
                ]);
            }
            $list.extend([
                tune!(group, "side stiffness (x)", 0.01, axles[$at].side_stiffness),
                tune!(group, "side peak (x)", 0.01, axles[$at].side_peak),
            ]);
        }
    };
}

/// Every tunable number of this chassis, group by group: as many axles
/// and gears as it has, up to four and six.
pub fn tunables(chassis: &Chassis) -> Vec<Tunable> {
    let mut list = vec![
        tune!("suspension", "travel up (m)", 0.005, suspension.travel_up),
        tune!(
            "suspension",
            "travel down (m)",
            0.005,
            suspension.travel_down
        ),
        tune!("suspension", "damping, bump", 0.01, suspension.damping_bump),
        tune!(
            "suspension",
            "damping, rebound",
            0.01,
            suspension.damping_rebound
        ),
        tune!(
            "suspension",
            "bump stop (m)",
            0.005,
            suspension.bump_stop_length
        ),
        tune!(
            "suspension",
            "bump stop rate (x)",
            0.5,
            suspension.bump_stop_rate
        ),
        tune!(
            "suspension",
            "bump stop return",
            0.05,
            suspension.bump_stop_return
        ),
        tune!(
            "suspension",
            "leaf friction",
            0.01,
            suspension.leaf_friction
        ),
    ];
    axle!(list, chassis, 0);
    axle!(list, chassis, 1);
    axle!(list, chassis, 2);
    axle!(list, chassis, 3);
    list.extend([
        tune!("steering", "inner lock (deg)", 0.5, steering.max_angle),
        tune!("steering", "lock to lock (s)", 0.05, steering.lock_time),
        tune!("steering", "half rate at (m/s)", 0.5, steering.slow_speed),
        tune!("steering", "wheel turns", 0.1, steering.wheel_turns),
        tune!("brakes", "peak (g)", 0.01, brakes.peak_g),
        tune!("brakes", "front bias", 0.01, brakes.front_bias),
        tune!("brakes", "handbrake (N m)", 10.0, brakes.handbrake_nm),
        tune!("drag", "coefficient", 0.01, aero.drag_coefficient),
        tune!("drag", "frontal area (m2)", 0.05, aero.frontal_area),
        tune!("tyres", "wheel inertia (kg m2)", 0.1, tyres.wheel_inertia),
        tune!("tyres", "load sensitivity", 0.01, tyres.load_sensitivity),
        tune!("tyres", "falloff (x peak slip)", 0.25, tyres.falloff),
        tune!(
            "tyres",
            "spin counts (x peak slip)",
            0.25,
            tyres.spin_counts
        ),
        tune!("tyres", "hold below (m/s)", 0.1, tyres.low_speed),
        tune!("tyres", "sink resistance", 0.005, tyres.sink_resistance),
    ]);
    list.extend(powertrain(chassis));
    list.extend(dash(chassis));
    surface!(list, "tarmac", tarmac);
    surface!(list, "gravel", gravel);
    surface!(list, "grass", grass);
    surface!(list, "mud", mud);
    surface!(list, "sand", sand);
    surface!(list, "snow", snow);
    list
}

macro_rules! needle {
    ($list:ident, $name:ident) => {
        $list.extend([
            tune!(
                "needles",
                concat!(stringify!($name), " low (deg)"),
                1.0,
                dash.$name.low_angle
            ),
            tune!(
                "needles",
                concat!(stringify!($name), " high (deg)"),
                1.0,
                dash.$name.high_angle
            ),
        ]);
    };
}

macro_rules! throw {
    ($list:ident, $label:expr, $name:ident) => {
        $list.extend([
            tune!("levers", concat!($label, " off (deg)"), 0.5, dash.$name.off),
            tune!("levers", concat!($label, " on (deg)"), 0.5, dash.$name.on),
        ]);
    };
}

macro_rules! gear_pose {
    ($list:ident, $label:expr, $($place:tt)+) => {
        $list.extend([
            tune!(
                "gear lever",
                concat!($label, " fore (deg)"),
                0.5,
                dash.gear.$($place)+.fore
            ),
            tune!(
                "gear lever",
                concat!($label, " across (deg)"),
                0.5,
                dash.gear.$($place)+.across
            ),
        ]);
    };
}

/// The same for a forward gear the chassis has.
macro_rules! forward_pose {
    ($list:ident, $chassis:ident, $label:expr, $at:literal) => {
        if $chassis.dash.gear.forward.len() > $at {
            gear_pose!($list, $label, forward[$at]);
        }
    };
}

macro_rules! forward_ratio {
    ($list:ident, $chassis:ident, $label:expr, $at:literal) => {
        if $chassis.powertrain.gearbox.forward.len() > $at {
            $list.push(tune!(
                "gearbox",
                $label,
                0.01,
                powertrain.gearbox.forward[$at]
            ));
        }
    };
}

/// The dashboard's stored poses: needle sweeps and lever positions.
fn dash(chassis: &Chassis) -> Vec<Tunable> {
    let mut list = Vec::new();
    needle!(list, speed);
    needle!(list, amp);
    needle!(list, oil);
    needle!(list, temp);
    needle!(list, fuel);
    gear_pose!(list, "neutral", neutral);
    forward_pose!(list, chassis, "first", 0);
    forward_pose!(list, chassis, "second", 1);
    forward_pose!(list, chassis, "third", 2);
    forward_pose!(list, chassis, "fourth", 3);
    forward_pose!(list, chassis, "fifth", 4);
    forward_pose!(list, chassis, "sixth", 5);
    gear_pose!(list, "reverse", reverse);
    throw!(list, "front axle", transfer_front);
    throw!(list, "range", transfer_range);
    throw!(list, "handbrake", handbrake);
    throw!(list, "clutch pedal", pedal_clutch);
    throw!(list, "brake pedal", pedal_brake);
    throw!(list, "throttle pedal", pedal_throttle);
    list
}

/// The powertrain's numbers. The torque curve is a table and is changed
/// in the file.
fn powertrain(chassis: &Chassis) -> Vec<Tunable> {
    let mut list = vec![
        tune!("engine", "idle (rpm)", 10.0, powertrain.engine.idle_rpm),
        tune!("engine", "limit (rpm)", 50.0, powertrain.engine.limit_rpm),
        tune!(
            "engine",
            "limit band (rpm)",
            10.0,
            powertrain.engine.limit_band_rpm
        ),
        tune!(
            "engine",
            "stalls below (rpm)",
            10.0,
            powertrain.engine.stall_rpm
        ),
        tune!("engine", "friction (N m)", 1.0, powertrain.engine.friction),
        tune!(
            "engine",
            "friction per rpm",
            0.001,
            powertrain.engine.friction_per_rpm
        ),
        tune!("engine", "inertia (kg m2)", 0.01, powertrain.engine.inertia),
        tune!(
            "engine",
            "idle authority",
            0.01,
            powertrain.engine.idle_authority
        ),
        tune!("engine", "idle gain", 0.1, powertrain.engine.idle_gain),
        tune!(
            "engine",
            "lug shudder (N m)",
            5.0,
            powertrain.engine.lug_shudder
        ),
        tune!(
            "engine",
            "compression (N m)",
            5.0,
            powertrain.engine.compression
        ),
        tune!(
            "engine",
            "starter (N m)",
            5.0,
            powertrain.engine.starter_torque
        ),
        tune!(
            "engine",
            "starter free (rpm)",
            10.0,
            powertrain.engine.starter_rpm
        ),
        tune!(
            "engine",
            "catches above (rpm)",
            10.0,
            powertrain.engine.catch_rpm
        ),
        tune!(
            "engine",
            "catch, warm (s)",
            0.05,
            powertrain.engine.catch_warm_s
        ),
        tune!(
            "engine",
            "catch, cold (s)",
            0.05,
            powertrain.engine.catch_cold_s
        ),
        tune!("clutch", "capacity (N m)", 5.0, powertrain.clutch.capacity),
        tune!("clutch", "take-up (s)", 0.05, powertrain.clutch.engage_time),
        tune!("clutch", "bites at (rpm)", 10.0, powertrain.clutch.bite_rpm),
        tune!("clutch", "home at (rpm)", 10.0, powertrain.clutch.home_rpm),
        tune!(
            "clutch",
            "lets go below (rpm)",
            10.0,
            powertrain.clutch.release_rpm
        ),
    ];
    forward_ratio!(list, chassis, "1st", 0);
    forward_ratio!(list, chassis, "2nd", 1);
    forward_ratio!(list, chassis, "3rd", 2);
    forward_ratio!(list, chassis, "4th", 3);
    forward_ratio!(list, chassis, "5th", 4);
    forward_ratio!(list, chassis, "6th", 5);
    list.extend([
        tune!("gearbox", "reverse", 0.01, powertrain.gearbox.reverse),
        tune!(
            "gearbox",
            "match within (rpm)",
            10.0,
            powertrain.gearbox.match_rpm
        ),
        tune!(
            "gearbox",
            "crash below (m/s)",
            0.1,
            powertrain.gearbox.crash_speed
        ),
        tune!("transfer", "high", 0.01, powertrain.transfer.high),
        tune!("transfer", "low", 0.01, powertrain.transfer.low),
        tune!(
            "transfer",
            "final drive",
            0.01,
            powertrain.transfer.final_drive
        ),
        tune!(
            "transfer",
            "efficiency",
            0.01,
            powertrain.transfer.efficiency
        ),
        tune!(
            "transfer",
            "low below (m/s)",
            0.1,
            powertrain.transfer.low_below
        ),
        tune!("fuel", "idle (L/h)", 0.1, powertrain.fuel.idle_lph),
        tune!("fuel", "per kWh (L)", 0.01, powertrain.fuel.per_kwh),
    ]);
    list
}

/// The groups of [`tunables`], in order.
pub fn groups(list: &[Tunable]) -> Vec<&'static str> {
    let mut groups: Vec<&'static str> = Vec::new();
    for tunable in list {
        if !groups.contains(&tunable.group) {
            groups.push(tunable.group);
        }
    }
    groups
}

impl Chassis {
    /// The wheels of the axles that are always driven, in the axles'
    /// order: they turn as one shaft.
    pub fn shaft(&self) -> impl Iterator<Item = [usize; 2]> + '_ {
        self.axles
            .iter()
            .filter(|axle| axle.driven == Driven::Always)
            .map(|axle| [axle.left, axle.right])
    }

    /// The axles behind the front one.
    pub fn rear(&self) -> &[Axle] {
        &self.axles[1..]
    }

    /// From the steered axle to the middle of the others, metres: what
    /// the steering's geometry turns about. `centres` are the wheels'.
    pub fn wheelbase(&self, centres: &[bevy::math::Vec3]) -> f32 {
        let behind = self.rear();
        let middle =
            behind.iter().map(|axle| centres[axle.left].z).sum::<f32>() / behind.len() as f32;
        (middle - centres[self.axles[0].left].z).abs()
    }

    /// The other axle of the bogie this axle is on.
    pub fn bogie_mate(&self, axle: usize) -> Option<usize> {
        let (ahead, behind) = self.bogie.as_ref()?.axles;
        match axle {
            axle if axle == ahead => Some(behind),
            axle if axle == behind => Some(ahead),
            _ => None,
        }
    }

    /// What must hold of the numbers; `wheels` is how many wheels the
    /// definition has.
    pub fn check(&self, wheels: usize) -> Result<(), String> {
        let suspension = &self.suspension;
        if suspension.travel_up <= 0.0 || suspension.travel_down <= 0.0 {
            return Err("suspension travel must be above zero".into());
        }
        if suspension.bump_stop_length <= 0.0 || suspension.bump_stop_length > suspension.travel_up
        {
            return Err("the bump stop must lie within the upward travel".into());
        }
        if self.axles.len() < 2 {
            return Err("a chassis has two axles or more, front first".into());
        }
        if !self.axles[0].steered || self.axles[1..].iter().any(|axle| axle.steered) {
            return Err("the first axle is the one that steers, and the only one".into());
        }
        let mut seen = vec![false; wheels];
        for axle in &self.axles {
            for wheel in [axle.left, axle.right] {
                match seen.get_mut(wheel) {
                    Some(seen) if !*seen => *seen = true,
                    Some(_) => return Err(format!("wheel {wheel} is on two axles")),
                    None => return Err(format!("axle {} names wheel {wheel}", axle.node)),
                }
            }
            if axle.bump_cut < 0.0
                || axle.bump_cut >= suspension.travel_up - suspension.bump_stop_length
                || axle.roll_limit < 0.0
            {
                return Err(format!(
                    "axle {}: the bump cut must leave travel below the stop",
                    axle.node
                ));
            }
            if axle.side_stiffness <= 0.0 || axle.side_peak <= 0.0 {
                return Err(format!(
                    "axle {}: the side grip's multiples must be above zero",
                    axle.node
                ));
            }
            if axle.frequency_hz <= 0.0 || axle.spring_track <= 0.0 {
                return Err(format!(
                    "axle {} needs a frequency and a spring track",
                    axle.node
                ));
            }
        }
        if seen.iter().any(|seen| !seen) {
            return Err("every wheel must be on an axle".into());
        }
        if self.tyres.wheel_inertia <= 0.0 || self.tyres.falloff <= 1.0 {
            return Err("tyres need a wheel inertia and a falloff above 1".into());
        }
        if self.tyres.spin_counts < 1.0 {
            return Err("tyres: a forward slip counts up to its peak at least".into());
        }
        for surface in Surface::ALL {
            let grip = self.tyres.grip(surface);
            for curve in [grip.long, grip.lat] {
                if curve.stiffness <= 0.0 || curve.peak <= 0.0 || curve.sliding > curve.peak {
                    return Err(format!(
                        "tyres on {}: a curve needs a stiffness and a peak no lower than sliding",
                        surface.name()
                    ));
                }
            }
        }
        if self.steering.lock_time <= 0.0 || self.steering.max_angle <= 0.0 {
            return Err("steering needs a lock and a lock time".into());
        }
        if self.axles[0].driven == Driven::Always
            || self.axles[1..]
                .iter()
                .any(|axle| !matches!(axle.driven, Driven::Always | Driven::Never))
            || self.shaft().next().is_none()
        {
            return Err(
                "an axle behind the front is always driven (or never), and the front is not".into(),
            );
        }
        if self.shaft().count() > 1 + Beside::MOST {
            return Err(format!(
                "no more than {} axles are always driven",
                1 + Beside::MOST
            ));
        }
        if let Driven::Centre(share) = self.axles[0].driven
            && !(share > 0.0 && share < 1.0)
        {
            return Err("a centre differential sends the front a share between 0 and 1".into());
        }
        if let Some(bogie) = &self.bogie {
            let (ahead, behind) = bogie.axles;
            if ahead == 0 || ahead >= behind || behind >= self.axles.len() || bogie.arm <= 0.0 {
                return Err(
                    "the bogie is over two axles behind the front, on beams of some length".into(),
                );
            }
        }
        if self.dash.gear.forward.len() != self.powertrain.gearbox.forward.len() {
            return Err("the gear lever needs a pose for each forward gear".into());
        }
        self.controls
            .check()
            .map_err(|reason| format!("controls: {reason}"))?;
        self.powertrain
            .check()
            .map_err(|reason| format!("powertrain: {reason}"))
    }
}
