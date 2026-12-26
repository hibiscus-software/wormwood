/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How a vehicle is driven by hand (handoff V5), as its data file has it
//! (`chassis.controls`): how the keys become pedals and steering, the gear
//! lever's gate, the key, the lamps, the wipers, the indicators and where
//! each switch on the dashboard sits in each of its states.
//! `super::super::controls` runs them.

use serde::Deserialize;

use super::present;

/// How fast a held key presses a pedal, and how fast it comes up when the
/// key is let go: seconds for the whole travel.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pedals {
    pub throttle_press: f32,
    pub throttle_release: f32,
    pub brake_press: f32,
    pub brake_release: f32,
    pub clutch_press: f32,
    pub clutch_release: f32,
    /// A key is down or up and a foot is not: the foot on the brake key
    /// presses only as far as the front wheels still turn. When one
    /// locks above `brake_lock_speed` m/s it comes up at `brake_ease`
    /// (seconds for the whole travel) to no less than `brake_least`, and
    /// feels its way down again at `brake_find`.
    pub brake_ease: f32,
    pub brake_find: f32,
    pub brake_least: f32,
    pub brake_lock_speed: f32,
}

/// Steering by keys. The rate the wheel turns at is the steering's own
/// (`chassis.steering`); this is what a key asks for.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct KeySteering {
    /// A held key asks for the lock that would corner this hard, g, or
    /// at `limit_grip` of the side grip the front tyres have on what
    /// they stand on if that is less (handoff V6b: 0.6 g is more than
    /// gravel, grass or mud have), and never less than `least_angle` at
    /// the road wheels, degrees.
    pub limit_g: f32,
    pub limit_grip: f32,
    pub least_angle: f32,
    /// The vehicle pushes wide of where its front wheels point: this
    /// many degrees more at the road wheels for each g it corners at.
    /// The key's lock has it added, so that a key gets the g it asks
    /// for at speed too (Cody, after V6b: it turned too little and too
    /// slowly when going fast).
    pub understeer: f32,
    /// Let go, the wheel comes back to the middle at this rate (locks a
    /// second) at `centre_speed` m/s with the front tyres carrying what
    /// they do at rest: in proportion to the speed up to `centre_most`
    /// times that, and to the front tyres' load. Not at all standing.
    pub centre_rate: f32,
    pub centre_speed: f32,
    pub centre_most: f32,
    /// With no key held and the wheel back in the middle, the hands keep
    /// the vehicle on the heading it has, as a driver looking down the
    /// road does without thinking (handoff V6): from `line_speed` m/s,
    /// once it turns slower than `line_settle` rad/s, they take a heading
    /// error out in about `line_time` seconds with no more than
    /// `line_most` of the lock, and give the line up when the vehicle is
    /// more than `line_lost` degrees off it.
    pub line_speed: f32,
    pub line_settle: f32,
    pub line_time: f32,
    pub line_most: f32,
    pub line_lost: f32,
    /// A slide (handoff V6b). With no key held the wheel does not come
    /// back to the middle of the body but to the way the rear axle is
    /// going: once the rear tyres slip sideways by more than
    /// `slide_from` of the slip angle of their peak, the wheel turns
    /// into the slide by `slide_follow` of what they slip beyond that,
    /// at the rate it comes back at, as caster does on a real car.
    pub slide_from: f32,
    pub slide_follow: f32,
    /// The steering help (a setting): from `help_from` of that slip
    /// angle on, a key held into the turn turns the wheel no further in
    /// but `help_lock` of the slide's angle the other way, and a key
    /// held against the slide may turn the wheel as far as the slide
    /// goes.
    pub help_from: f32,
    pub help_lock: f32,
}

/// The gear lever's gate, worked by the mouse while the shifter is held.
/// Its slots are where the lever leans in each gear (`dash.gear`), joined
/// by the neutral channel across them.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Gate {
    /// Centimetres of mouse travel from the end of one slot to the end of
    /// the one opposite, at a mouse sensitivity of 1, and how many counts
    /// the mouse gives for a centimetre.
    pub throw_cm: f32,
    pub counts_per_cm: f32,
    /// A gear is asked for with the knob this share of the way down its
    /// slot, and let go once it is back to `release`.
    pub select: f32,
    pub release: f32,
    /// A gear that is refused stops the knob this share of the way in.
    pub mouth: f32,
    /// The knob goes into a slot from this far to either side of it in
    /// the channel, as a share of the distance between two planes.
    pub snap: f32,
    /// What the refusal line says of a gear without synchromesh on the
    /// move.
    pub too_fast: String,
    /// With the setting `automatic_gearbox` on (`controls::auto`), by
    /// what the engine turns at in a gear at the road speed: a forward
    /// gear gives way to the next up above `auto_up_rpm` with the
    /// throttle well down and above `auto_up_easy_rpm` with a light
    /// foot, and to the next down below `auto_down_rpm`, or with the
    /// throttle well down when the engine would turn slower than
    /// `auto_kick_rpm` in it; no sooner than `auto_dwell_s` after the
    /// last change went in.
    pub auto_up_rpm: f32,
    pub auto_up_easy_rpm: f32,
    pub auto_down_rpm: f32,
    pub auto_kick_rpm: f32,
    pub auto_dwell_s: f32,
}

/// A panel that must be shut for something to be done, and what the
/// prompt says while it is not.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Blocked {
    pub panel: String,
    pub refusal: String,
}

/// The ignition switch.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Ignition {
    /// The key held this long turns the starter, seconds; let go sooner
    /// it was a tap.
    pub hold_s: f32,
    /// Nobody turns it without the key (handoff V7 has keys), and what
    /// the prompt then says.
    pub requires_key: bool,
    pub no_key: String,
    /// The key does not turn on, and the starter does not turn, while
    /// one of these panels is at all open: a tilted cab (handoff VT1).
    #[serde(default)]
    pub blocked: Vec<Blocked>,
    /// What the prompt says to whoever is at the key.
    #[serde(default)]
    pub hints: StartHints,
}

/// What a driver is told about starting and leaving (handoff VT1c). A
/// vehicle's file may word any of them its own way; left out, every
/// vehicle says the same.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct StartHints {
    /// Sitting down at the wheel of an engine that is off; `{key}` is
    /// the key the ignition is bound to.
    pub hold_to_start: String,
    /// While the key is held and the engine has not caught, the first
    /// that applies. No battery in any of its places.
    pub no_battery: String,
    /// One of several is not fitted: its slot's name goes before this.
    pub missing: String,
    pub battery_flat: String,
    pub no_fuel: String,
    /// A gear is in with the clutch home.
    pub in_gear: String,
    /// It turns, and must for at least `cold_from_s` seconds in all.
    pub cold: String,
    pub cold_from_s: f32,
    /// Getting out with the handbrake off.
    pub handbrake_off: String,
}

impl Default for StartHints {
    fn default() -> Self {
        Self {
            hold_to_start: "Hold {key} to start".to_owned(),
            no_battery: "No battery".to_owned(),
            missing: "missing".to_owned(),
            battery_flat: "Battery flat".to_owned(),
            no_fuel: "Out of fuel".to_owned(),
            in_gear: "In gear: press the clutch".to_owned(),
            cold: "Cold engine: keep holding".to_owned(),
            cold_from_s: 2.0,
            handbrake_off: "Handbrake off".to_owned(),
        }
    }
}

/// A lamp that lights the world: a cone from a node.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Beam {
    /// Lumens, the cone's half angle (degrees) and how far it is lit,
    /// metres.
    pub lumens: f32,
    pub angle: f32,
    pub range: f32,
    /// Degrees the beam's axis is aimed below the level.
    pub dip: f32,
}

/// A lens that glows: the node it is drawn under and its material in the
/// model. Where several meshes under the node share the material, the one
/// about the node `near` is meant.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Lens {
    pub node: String,
    pub material: String,
    #[serde(default)]
    pub near: Option<String>,
    /// The material has a map of where it glows (white on the lens,
    /// black elsewhere): lit, the glow is the map times the colour.
    /// Without one the whole material glows.
    #[serde(default)]
    pub mapped: bool,
}

/// The lamps.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Lamps {
    /// The nodes the headlamps shine from, and their two beams.
    pub head: Vec<String>,
    pub dim: Beam,
    pub bright: Beam,
    /// Linear red, green, blue of a tungsten filament.
    pub head_colour: (f32, f32, f32),
    /// The headlamps' lenses and what they glow with: dim, bright.
    pub head_lens: Vec<Lens>,
    pub head_glow: [(f32, f32, f32); 2],
    /// The tail lamps: their nodes, lumens with the lights on and under
    /// braking, how far they light, and their colour.
    pub tail: Vec<String>,
    pub tail_lumens: f32,
    pub brake_lumens: f32,
    pub tail_range: f32,
    pub tail_colour: (f32, f32, f32),
    pub tail_lens: Vec<Lens>,
    pub tail_glow: [(f32, f32, f32); 2],
    /// The brake lamps light with the pedal further down than this.
    pub brake_above: f32,
    /// The lamp that lights the dashboard with the lights on.
    pub dash: String,
    pub dash_lumens: f32,
    pub dash_range: f32,
    pub dash_colour: (f32, f32, f32),
    /// The tell-tale that flashes with the indicators, and the lens of
    /// the hazard switch.
    /// A vehicle may be without either.
    #[serde(default, deserialize_with = "present")]
    pub turn_lens: Option<Lens>,
    #[serde(default)]
    pub turn_glow: (f32, f32, f32),
    #[serde(default, deserialize_with = "present")]
    pub hazard_lens: Option<Lens>,
    #[serde(default)]
    pub hazard_glow: (f32, f32, f32),
    /// The indicator lamps outside and what they glow with. One mesh
    /// holds both sides: it is cut in two along the vehicle's middle.
    pub signal_lens: Vec<Lens>,
    pub signal_glow: (f32, f32, f32),
    /// The lamps are at full brightness with the battery above the second
    /// share of its charge, and out below the first.
    pub charge: (f32, f32),
    /// What the eye of someone at the vehicle adapts to with the
    /// headlamps dipped and on main beam, lux (`sky::LampLight`), and the
    /// distance from the vehicle at which that has fallen to half,
    /// metres.
    pub adapt_lux: (f32, f32),
    pub adapt_distance: f32,
    /// Every other lamp of the model (handoff VT1): its lenses, what
    /// they glow with and what lights them. A lamp nothing switches
    /// is listed too, so that it is dark: some models store their
    /// lamps lit.
    #[serde(default)]
    pub more: Vec<LampGroup>,
    /// What lights the fog lamps and the spot lamps of a vehicle that
    /// has them (handoff VT1b): `Cab.fog` and `Cab.spot` are these, and
    /// a lens in `more` that is `by: Fog` or `by: Spot` follows them, as
    /// their glow and the fog lamps' beams do. Nothing, until a switch
    /// is given them.
    #[serde(default)]
    pub fog: LitBy,
    #[serde(default)]
    pub spot: LitBy,
}

/// What lights a lamp.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LitBy {
    /// The lights' switch, at either of its lit states.
    Lights,
    /// The lights' switch at main beam.
    Bright,
    /// The brake pedal.
    Brake,
    /// Reverse gear, with the key on.
    Reverse,
    /// Nothing yet.
    #[default]
    Nothing,
    /// As the fog lamps are, and as the spot lamps are (`Lamps::fog`,
    /// `Lamps::spot`): for their lenses.
    Fog,
    Spot,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LampGroup {
    pub lens: Vec<Lens>,
    pub glow: (f32, f32, f32),
    pub by: LitBy,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Indicators {
    /// Flashes a second.
    pub hz: f32,
    /// The indicator is armed once the wheel is turned this far its way
    /// (a share of full lock) and cancels when it comes back inside
    /// `cancel`.
    pub arm: f32,
    pub cancel: f32,
    /// The stalk: the part, and its angle for left (right is the other
    /// way).
    pub stalk: String,
    pub stalk_angle: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Wipers {
    /// The arms, each a part, with the angle it is parked at and the
    /// angle at the far end of its sweep.
    pub arms: Vec<(String, f32, f32)>,
    /// Sweeps there and back a minute.
    pub per_minute: f32,
    /// They do not run with this panel open at all, and what the prompt
    /// then says.
    pub blocked_by: Option<String>,
    pub refusal: String,
}

/// A switch on the dashboard: the part, and where it sits in each of its
/// states (degrees, or millimetres for one that slides).
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    pub part: String,
    pub poses: Vec<f32>,
}

/// The switches, with their states in order.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Switches {
    /// Off, on, starting.
    pub ignition: Switch,
    /// Off, dim, bright.
    pub lights: Switch,
    /// Off, on.
    pub wipers: Switch,
    /// Off, on.
    pub hazard: Switch,
    /// Left tank, right tank. Not on a vehicle with one tank.
    #[serde(default, deserialize_with = "present")]
    pub fuel: Option<Switch>,
    /// In, out. Not on a diesel.
    #[serde(default, deserialize_with = "present")]
    pub choke: Option<Switch>,
    pub hand_throttle: Switch,
    /// Let go, pressed.
    pub horn: Switch,
    /// Seconds a switch takes to move.
    pub seconds: f32,
    /// What the hand throttle holds the engine at when pulled, 0 to 1.
    pub hand_throttle_out: f32,
}

impl Switches {
    pub fn all(&self) -> [Option<&Switch>; 8] {
        [
            Some(&self.ignition),
            Some(&self.lights),
            Some(&self.wipers),
            Some(&self.hazard),
            self.fuel.as_ref(),
            self.choke.as_ref(),
            Some(&self.hand_throttle),
            Some(&self.horn),
        ]
    }
}

/// How the vehicle is driven by hand.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Controls {
    pub pedals: Pedals,
    pub steering: KeySteering,
    pub gate: Gate,
    pub ignition: Ignition,
    pub lamps: Lamps,
    pub indicators: Indicators,
    pub wipers: Wipers,
    pub switches: Switches,
    /// What the refusal line says when the range lever is refused: with
    /// the front axle free, and on the move (the speed is the transfer
    /// case's own, `transfer.low_below`).
    pub range_needs_front: String,
    pub range_too_fast: String,
    /// And when the front axle's lever is, with low range in.
    pub front_needs_high: String,
}

/// Where what the controls name is in the definition.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlsRig {
    /// The switches' parts, in the order of [`Switches::all`].
    /// None for a switch the vehicle is without.
    pub switches: [Option<usize>; 8],
    pub stalk: usize,
    /// The wiper arms' parts.
    pub wipers: Vec<usize>,
    /// The panel that stops the wipers.
    pub blocked_by: Option<usize>,
    /// The panels that must be shut for the key to turn, each with its
    /// refusal.
    pub key_blocked: Vec<(usize, String)>,
    /// The nodes of the headlamps, the tail lamps and the dashboard's
    /// lamp, in the model.
    pub head: Vec<usize>,
    pub tail: Vec<usize>,
    pub dash: usize,
}

impl ControlsRig {
    /// Finds what the controls name, or says what is missing.
    pub fn find(def: &super::VehicleDef, controls: &Controls) -> Result<Self, String> {
        let part = |name: &str| {
            def.parts
                .iter()
                .position(|part| part.node == name)
                .ok_or_else(|| format!("the controls name {name}, which is not a part"))
        };
        let node = |name: &String| {
            def.model
                .index(name)
                .filter(|_| def.lights.contains(name))
                .ok_or_else(|| format!("the controls name {name}, which is not in `lights`"))
        };
        let mut switches = [None; 8];
        for (at, switch) in controls.switches.all().into_iter().enumerate() {
            let Some(switch) = switch else {
                continue;
            };
            let found = part(&switch.part)?;
            switches[at] = Some(found);
            let (low, high) = def.parts[found].range;
            if switch.poses.iter().any(|pose| !(low..=high).contains(pose)) {
                return Err(format!("{} is posed outside its travel", switch.part));
            }
        }
        let wipers = &controls.wipers;
        Ok(Self {
            switches,
            stalk: part(&controls.indicators.stalk)?,
            wipers: wipers
                .arms
                .iter()
                .map(|(arm, ..)| part(arm))
                .collect::<Result<_, _>>()?,
            blocked_by: match &wipers.blocked_by {
                Some(panel) => {
                    Some(def.panel(panel).ok_or_else(|| {
                        format!("the wipers name panel {panel}, which is not one")
                    })?)
                }
                None => None,
            },
            head: controls
                .lamps
                .head
                .iter()
                .map(node)
                .collect::<Result<_, _>>()?,
            tail: controls
                .lamps
                .tail
                .iter()
                .map(node)
                .collect::<Result<_, _>>()?,
            dash: node(&controls.lamps.dash)?,
            key_blocked: controls
                .ignition
                .blocked
                .iter()
                .map(|blocked| {
                    let panel = def.panel(&blocked.panel).ok_or_else(|| {
                        format!("the key names panel {}, which is not one", blocked.panel)
                    })?;
                    Ok((panel, blocked.refusal.clone()))
                })
                .collect::<Result<_, String>>()?,
        })
    }
}

impl Controls {
    pub fn check(&self) -> Result<(), String> {
        let pedals = &self.pedals;
        let times = [
            pedals.throttle_press,
            pedals.throttle_release,
            pedals.brake_press,
            pedals.brake_release,
            pedals.clutch_press,
            pedals.clutch_release,
            self.switches.seconds,
            self.ignition.hold_s,
        ];
        if times.iter().any(|time| *time <= 0.0) {
            return Err("the controls' times are above zero".into());
        }
        let steering = &self.steering;
        if steering.limit_g <= 0.0
            || steering.limit_grip <= 0.0
            || steering.slide_from < 0.0
            || steering.help_from < 0.0
            || !(0.0..=1.5).contains(&steering.slide_follow)
            || !(0.0..=1.5).contains(&steering.help_lock)
        {
            return Err("key steering needs its limits, and a slide's shares from 0 to 1.5".into());
        }
        let gate = &self.gate;
        if gate.throw_cm <= 0.0
            || gate.counts_per_cm <= 0.0
            || !(gate.release < gate.select && gate.select <= 1.0)
            || !(0.0..gate.release).contains(&gate.mouth)
        {
            return Err("the gate needs a throw, and mouth < release < select <= 1".into());
        }
        if self.indicators.hz <= 0.0 || self.indicators.cancel >= self.indicators.arm {
            return Err("the indicators flash, and cancel inside where they arm".into());
        }
        if self.wipers.per_minute <= 0.0 {
            return Err("the wipers need a rate".into());
        }
        if [self.lamps.fog, self.lamps.spot]
            .iter()
            .any(|by| matches!(by, LitBy::Fog | LitBy::Spot))
        {
            return Err("the fog and spot lamps are lit by a switch, not by themselves".into());
        }
        let states = [3, 3, 2, 2, 2, 2, 2, 2];
        for (switch, states) in self.switches.all().into_iter().zip(states) {
            if let Some(switch) = switch
                && switch.poses.len() != states
            {
                return Err(format!("{} has {states} states", switch.part));
            }
        }
        Ok(())
    }
}
