/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a vehicle sounds like (handoff V9): the `audio` block of its data
//! file. Which sound each message plays and where on the vehicle it comes
//! from, the engine's layers, the tyres' loops for each kind of ground,
//! and how the cab muffles what is heard through it. A vehicle without
//! the block is silent. `audio::vehicle` plays it; nothing here does.
//!
//! Sounds are named by their ID in `assets/audio/manifest.ron`; their
//! files are in `folder` under `assets/audio/`, and each one's playback
//! gain is in `assets/data/audio_levels.ron`. A `gain_db` here is added
//! to that for one use of the sound.

use std::collections::HashMap;

use bevy::prelude::*;
use serde::Deserialize;

use super::{VehicleDef, parts::Reservoir};

/// What a sound is of, for how far it carries and how the cab changes it.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Class {
    /// The engine, its exhaust and its starter.
    Engine,
    /// Tyres on the ground.
    Rolling,
    /// Doors, knocks, the body and what hits it.
    Body,
    /// What is inside the cab: switches, levers, the key, the seat.
    Cab,
    /// Work done on the vehicle from outside.
    Work,
    Horn,
}

impl Class {
    pub const ALL: [Class; 6] = [
        Class::Engine,
        Class::Rolling,
        Class::Body,
        Class::Cab,
        Class::Work,
        Class::Horn,
    ];

    /// Made inside the cab: close and clear to whoever sits in it, quiet
    /// and muffled outside. The others are the other way round.
    pub fn inside(self) -> bool {
        self == Class::Cab
    }
}

/// How far a class of sound carries.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    /// Metres at which it is at its own level; it falls 6 dB for each
    /// doubling beyond.
    pub reference: f32,
    /// Metres beyond which it is not played at all. It fades out over the
    /// last tenth.
    pub cut_off: f32,
}

/// Where on the vehicle a sound comes from.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub enum Place {
    /// A node of the model, where it rests.
    Node(String),
    /// A point in the vehicle's frame.
    At(f32, f32, f32),
    /// The wheel the message is about.
    Wheel,
    /// The socket of the slot the message is about.
    Slot,
    /// The panel that moved.
    Panel,
    /// The seat that was taken.
    Seat,
    /// The tank, radiator or sump that is poured into.
    Reservoir,
}

/// One use of a one-shot sound.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub sound: String,
    pub at: Place,
    pub class: Class,
    #[serde(default)]
    pub gain_db: f32,
    #[serde(default = "one")]
    pub pitch: f32,
}

fn one() -> f32 {
    1.0
}

/// What a one-shot is played for: a message of the vehicle's, or
/// something seen of its state.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    StarterClick,
    EngineStarted,
    EngineStopped,
    /// `EngineStalled` and `EngineSeized`.
    EngineStalled,
    Backfire,
    Misfire,
    /// `GearChanged`, when the gear itself did.
    GearChanged,
    GearGrind,
    TransferShifted,
    HandbrakeSet,
    HandbrakeReleased,
    /// A wheel came up hard against its load (a bump stop, a landing).
    Bump,
    /// `ImpactTaken`.
    Impact,
    SwitchClicked,
    /// `IndicatorTick`, lit and unlit.
    IndicatorOn,
    IndicatorOff,
    /// Each sweep of the wipers, as it begins.
    WiperSweep,
    /// `IgnitionTurned`, to any position.
    KeyTurned,
    /// A seat was taken.
    SeatTaken,
    WheelOnHub,
    /// `TyrePunctured`, the fast kind.
    TyreBurst,
}

/// When a panel's sound is played.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// As the panel begins to move.
    Start,
    /// So that the take's loudest moment meets the end of the travel: a
    /// slam.
    Lands,
}

/// The sounds of one panel.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PanelSound {
    pub panel: String,
    #[serde(default)]
    pub open: Option<(Shot, When)>,
    #[serde(default)]
    pub close: Option<(Shot, When)>,
}

/// The sound of a part going into its slot or coming out.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FittedSound {
    pub slot: String,
    pub shot: Shot,
}

/// A loop that plays while something goes on.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Held {
    /// `HornStarted` to `HornStopped`.
    Horn,
    /// While `WearState.steam` is above zero, as loud as it is.
    Steam,
    /// Work on a part, or a repair, with the wrench set.
    Wrench,
    /// Work on a wheel with the wheel wrench.
    WheelNuts,
    /// The jack while it moves.
    Jack,
    PourFuel,
    /// Coolant and oil, and the coolant let out.
    PourWater,
    Siphon,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HeldLoop {
    pub sound: String,
    pub at: Place,
    pub class: Class,
    #[serde(default)]
    pub gain_db: f32,
    /// Seconds it takes to come in, and to go.
    pub fade: (f32, f32),
}

/// How one-shots are varied each time they are played.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Variation {
    /// The pitch is within this share either side.
    pub pitch: f32,
    /// The gain is within this many dB either side.
    pub gain_db: f32,
}

/// One loop of the engine and the engine speed it was recorded at.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EngineLayer {
    pub sound: String,
    pub home_rpm: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EngineSound {
    /// The loops under throttle, by rising home speed.
    pub layers: Vec<EngineLayer>,
    /// The loop of a closed throttle in gear.
    pub overrun: EngineLayer,
    /// The least and the most a loop is played at, as a share of its own
    /// speed.
    pub pitch_range: (f32, f32),
    pub at: Place,
    pub exhaust: Place,
    /// The share of the engine's power that is heard from the exhaust.
    pub exhaust_share: f32,
    /// The throttle in effect at which the overrun loop is all there is,
    /// and at which there is none of it.
    pub overrun_throttle: (f32, f32),
    /// The engine speeds between which the overrun loop comes in, rpm: it
    /// is not heard at idle.
    pub overrun_rpm: (f32, f32),
    /// The gain at no load and at full load, dB.
    pub load_gain_db: (f32, f32),
    /// The low-pass on the engine's voices at no load and at full load,
    /// Hz.
    pub load_cutoff_hz: (f32, f32),
    /// A worn engine at idle: how far its pitch and its gain wander at
    /// `WearState.roughness` 1, as shares, and how fast, Hz.
    pub wobble_pitch: f32,
    pub wobble_gain: f32,
    pub wobble_hz: f32,
    /// A turn that misses: what the gain falls to, and for how long,
    /// seconds a turn.
    pub misfire_gain: f32,
    pub misfire_s: f32,
    /// Seconds after it fires that the loops begin to come in under the
    /// catch, the seconds they take, and the seconds they take to go when
    /// it is switched off and when it stalls.
    pub catch_delay_s: f32,
    pub catch_s: f32,
    pub stop_s: f32,
    pub stall_s: f32,
    /// Seconds over which the throttle and the load are followed.
    pub smooth_s: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StarterSound {
    /// The loops of a strong battery and of a weak one.
    pub strong: String,
    pub weak: String,
    pub at: Place,
    /// The starter's speed (`WearState.starter_speed`) below which only
    /// the weak loop is heard, and above which only the strong.
    pub weak_between: (f32, f32),
    /// The slowest the starter turns, and the pitch it is played at
    /// there; at full speed the pitch is 1.
    pub slowest: f32,
    pub slowest_pitch: f32,
    /// Seconds it takes to come in and to go.
    pub fade_s: f32,
}

/// The tyres' loop on one kind of ground.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SurfaceSound {
    pub sound: String,
    #[serde(default)]
    pub gain_db: f32,
    /// Hard ground: a sliding tyre squeals on it. On the rest it throws
    /// the ground about, and the loop is only louder.
    #[serde(default)]
    pub hard: bool,
    /// How much it shakes the body at speed, 0 to 1.
    #[serde(default)]
    pub rough: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RollingSound {
    /// By the surface's name (`Tarmac`, `Gravel`, `Grass`, `Mud`, `Sand`,
    /// `Snow`, `Water`).
    pub surfaces: HashMap<String, SurfaceSound>,
    /// The surface of ground that does not say what it is.
    pub unknown: String,
    /// The speeds, m/s, below which the tyres are silent and at which
    /// they are at their level, and the power the gain rises by between
    /// and beyond.
    pub speed: (f32, f32),
    pub speed_power: f32,
    /// The pitch at a standstill and at `pitch_speed`, m/s.
    pub pitch: (f32, f32),
    pub pitch_speed: f32,
    /// How much louder a tyre sliding on loose ground makes its loop, as
    /// a share, at the far end of `slip`.
    pub loose_boost: f32,
    /// The skid: its loop, and the slip as a multiple of the slip at the
    /// tyre's peak from which it is heard and at which it is full.
    pub skid: String,
    pub slip: (f32, f32),
    /// A tyre must slide this fast to be heard, m/s (silent, full).
    pub slide_speed: (f32, f32),
    /// A flat tyre: what its loop's pitch and gain are multiplied by.
    pub flat_pitch: f32,
    pub flat_gain: f32,
    /// The brakes' squeal: its loop, the speeds it is heard between,
    /// km/h, and the brake pedal it is full at.
    pub squeal: String,
    pub squeal_kmh: (f32, f32),
    pub squeal_brake: f32,
    /// The body's rattle: its loop, where, the wheels' vertical speed it
    /// begins at and is full at, m/s, and the road speed at which rough
    /// ground alone makes it full, m/s.
    pub rattle: String,
    pub rattle_at: Place,
    pub rattle_travel: (f32, f32),
    pub rattle_speed: f32,
    /// The canvas: its loop, where, the speed of the air over it that it
    /// begins at and is full at, km/h, and the share of the wind that
    /// counts as air over it.
    pub canvas: String,
    pub canvas_at: Place,
    pub canvas_kmh: (f32, f32),
    pub canvas_wind: f32,
    /// A bump: the load on a wheel, as a multiple of its load at rest,
    /// from which one is heard and at which it is loudest, the gain at
    /// the first, dB, and the least seconds between two of one wheel.
    pub bump_load: (f32, f32),
    pub bump_gain_db: f32,
    pub bump_every_s: f32,
}

/// How much a sound is changed by the cab between it and the listener.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Muffle {
    pub gain_db: f32,
    pub cutoff_hz: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CabinSound {
    /// The cab as a box in the vehicle's frame: a listener in it is
    /// inside.
    pub min: (f32, f32, f32),
    pub max: (f32, f32, f32),
    /// Seconds the inside amount takes to follow the listener.
    pub ease_s: f32,
    /// What lets sound through when it is open: a panel and how open the
    /// cab is with it fully open, 0 to 1. They add up.
    pub openings: Vec<(String, f32)>,
    /// How open the cab is with the soft top off.
    pub top_off: f32,
    /// What the shut cab does to the engine and the tyres for a listener
    /// inside, and to the cab's own sounds for one outside.
    pub outside_heard_inside: Muffle,
    pub inside_heard_outside: Muffle,
    /// How much louder the cab's own sounds are to a listener inside, dB.
    pub close_gain_db: f32,
}

/// A vehicle's `audio` block.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AudioDef {
    /// The sounds' folder under `assets/audio/`.
    pub folder: String,
    /// The soft top is on. It cannot be taken off yet; when it can, this
    /// is what it starts as.
    pub soft_top: bool,
    pub reach: HashMap<Class, Reach>,
    pub variation: Variation,
    pub engine: EngineSound,
    pub starter: StarterSound,
    pub rolling: RollingSound,
    pub cabin: CabinSound,
    pub cues: HashMap<Cue, Shot>,
    /// An impact: the closing speeds, km/h, at which it is at its
    /// quietest and at its own level, and the gain at the first, dB.
    pub impact_kmh: (f32, f32),
    pub impact_gain_db: f32,
    /// The least seconds between two misfires' pops.
    pub misfire_every_s: f32,
    pub panels: Vec<PanelSound>,
    pub fitted: Vec<FittedSound>,
    pub held: HashMap<Held, HeldLoop>,
}

/// What a message is about, for a [`Place`] that depends on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct About {
    pub wheel: Option<usize>,
    pub slot: Option<usize>,
    pub panel: Option<usize>,
    pub seat: Option<usize>,
    pub reservoir: Option<Reservoir>,
}

impl AudioDef {
    pub fn reach(&self, class: Class) -> Reach {
        self.reach.get(&class).copied().unwrap_or(Reach {
            reference: 1.0,
            cut_off: 0.0,
        })
    }

    /// The furthest any of it carries, metres.
    pub fn furthest(&self) -> f32 {
        self.reach
            .values()
            .map(|reach| reach.cut_off)
            .fold(0.0, f32::max)
    }

    /// The tyres' loop on a surface by its name.
    pub fn surface(&self, name: &str) -> Option<&SurfaceSound> {
        self.rolling
            .surfaces
            .get(name)
            .or_else(|| self.rolling.surfaces.get(&self.rolling.unknown))
    }

    /// Every one-shot use, with what it is for: the debug panel's
    /// buttons.
    pub fn shots(&self) -> Vec<(String, &Shot)> {
        let mut shots: Vec<(String, &Shot)> = self
            .cues
            .iter()
            .map(|(cue, shot)| (format!("{cue:?}"), shot))
            .collect();
        for panel in &self.panels {
            let ways = [("opens", &panel.open), ("closes", &panel.close)];
            for (way, shot) in ways {
                if let Some((shot, _)) = shot {
                    shots.push((format!("{} {way}", panel.panel), shot));
                }
            }
        }
        shots.extend(
            self.fitted
                .iter()
                .map(|fitted| (format!("{} fitted", fitted.slot), &fitted.shot)),
        );
        shots.sort_by(|a, b| (&a.1.sound, &a.0).cmp(&(&b.1.sound, &b.0)));
        shots
    }

    /// Every sound the block names, loops and one-shots.
    pub fn sounds(&self) -> Vec<&str> {
        let engine = &self.engine;
        let rolling = &self.rolling;
        let mut sounds: Vec<&str> = engine
            .layers
            .iter()
            .chain([&engine.overrun])
            .map(|layer| layer.sound.as_str())
            .chain([self.starter.strong.as_str(), self.starter.weak.as_str()])
            .chain(rolling.surfaces.values().map(|on| on.sound.as_str()))
            .chain([
                rolling.skid.as_str(),
                rolling.squeal.as_str(),
                rolling.rattle.as_str(),
                rolling.canvas.as_str(),
            ])
            .chain(self.held.values().map(|held| held.sound.as_str()))
            .chain(
                self.shots()
                    .into_iter()
                    .map(|(_, shot)| shot.sound.as_str()),
            )
            .collect();
        sounds.sort_unstable();
        sounds.dedup();
        sounds
    }

    /// Every place the block names.
    fn places(&self) -> Vec<&Place> {
        let (engine, rolling) = (&self.engine, &self.rolling);
        let mut places = vec![
            &engine.at,
            &engine.exhaust,
            &self.starter.at,
            &rolling.rattle_at,
            &rolling.canvas_at,
        ];
        places.extend(self.held.values().map(|held| &held.at));
        places.extend(self.shots().into_iter().map(|(_, shot)| &shot.at));
        places
    }
}

impl VehicleDef {
    /// Where a place is, in the vehicle's frame. A place that depends on
    /// what the message was about, and is not told, is the vehicle's
    /// centre of mass.
    pub fn sound_place(&self, place: &Place, about: About) -> Vec3 {
        let rest = |node: usize| self.model.to_root(node, |_, rest| *rest).translation;
        let named = |name: &str| self.model.index(name).map(rest);
        let found = match place {
            Place::Node(name) => named(name),
            Place::At(x, y, z) => Some(Vec3::new(*x, *y, *z)),
            Place::Wheel => about
                .wheel
                .and_then(|wheel| self.rig.wheel_centres.get(wheel).copied()),
            Place::Slot => about
                .slot
                .and_then(|slot| self.rig.fittings.slots.get(slot))
                .map(|slot| rest(slot.socket)),
            Place::Panel => about
                .panel
                .and_then(|panel| self.access.panels.get(panel))
                .and_then(|panel| panel.parts.first())
                .and_then(|&(part, ..)| self.rig.parts.get(part).copied())
                .map(rest),
            Place::Seat => about
                .seat
                .and_then(|seat| self.seats.get(seat))
                .and_then(|seat| named(&seat.socket)),
            Place::Reservoir => {
                about
                    .reservoir
                    .zip(self.fittings.as_ref())
                    .map(|(reservoir, fittings)| {
                        let fluids = &fittings.fluids;
                        Vec3::from(match reservoir {
                            Reservoir::Fuel(tank) => fluids.tanks_at[tank.min(1)],
                            Reservoir::Coolant => fluids.coolant_at,
                            Reservoir::Oil => fluids.oil_at,
                        })
                    })
            }
        };
        found.unwrap_or_else(|| self.centre_of_mass())
    }

    /// Checks the `audio` block against the rest of the definition.
    pub(super) fn check_audio(&self) -> Result<(), String> {
        let Some(audio) = &self.audio else {
            return Ok(());
        };
        for class in Class::ALL {
            let reach = audio
                .reach
                .get(&class)
                .ok_or(format!("audio: no reach for {class:?}"))?;
            if reach.reference <= 0.0 || reach.cut_off <= reach.reference {
                return Err(format!("audio: {class:?} must carry beyond its reference"));
            }
        }
        for place in audio.places() {
            if let Place::Node(name) = place
                && !self.model.has(name)
            {
                return Err(format!("audio: the model has no node {name}"));
            }
        }
        let engine = &audio.engine;
        let homes: Vec<f32> = engine.layers.iter().map(|layer| layer.home_rpm).collect();
        if homes.is_empty() || homes[0] <= 0.0 || !homes.is_sorted_by(|a, b| a < b) {
            return Err("audio: the engine's layers must rise from above zero".into());
        }
        if engine.overrun.home_rpm <= 0.0
            || engine.pitch_range.0 <= 0.0
            || engine.pitch_range.0 > 1.0
            || engine.pitch_range.1 < 1.0
        {
            return Err("audio: the engine's pitch range must span its own speed".into());
        }
        if !(0.0..=1.0).contains(&engine.exhaust_share) {
            return Err("audio: the exhaust's share is 0 to 1".into());
        }
        let rolling = &audio.rolling;
        if !rolling.surfaces.contains_key(&rolling.unknown) {
            return Err(format!("audio: no tyre loop for {}", rolling.unknown));
        }
        for panel in &audio.panels {
            if !self.panels.iter().any(|known| known.id == panel.panel) {
                return Err(format!("audio: no panel {}", panel.panel));
            }
        }
        for (panel, _) in &audio.cabin.openings {
            if !self.panels.iter().any(|known| known.id == *panel) {
                return Err(format!("audio: no panel {panel} to open the cab"));
            }
        }
        for fitted in &audio.fitted {
            let known = self
                .fittings
                .as_ref()
                .is_some_and(|fittings| fittings.slot(&fitted.slot).is_some());
            if !known {
                return Err(format!("audio: no slot {}", fitted.slot));
            }
        }
        Ok(())
    }
}
