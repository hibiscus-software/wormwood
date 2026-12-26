/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A vehicle's `effects` block (handoff V10): where its exhaust, steam,
//! drips, lamps and glass are, and how strong each of them is. All of
//! it is read by `vehicle::effects`; a vehicle without the block has no
//! effects. Points are in the vehicle's frame (x right, y up, z back).

use bevy::prelude::*;
use serde::Deserialize;

use super::{VehicleDef, audio::Place, present};
use crate::effects::Rgb;

type Xyz = (f32, f32, f32);

fn vec3(point: Xyz) -> Vec3 {
    Vec3::new(point.0, point.1, point.2)
}

/// A puff or a stream of quads: how each is made. Sizes are metres
/// across at first and at the end, lives seconds, speeds metres a
/// second, each least and most.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub colour: Rgb,
    /// How much of it shows at its thickest.
    pub alpha: f32,
    pub size_m: (f32, f32),
    pub life_s: (f32, f32),
    pub speed_ms: (f32, f32),
    /// Degrees it spreads about the way it is sent.
    pub spread_deg: f32,
    /// How fast it rises once it has the speed of the air, m/s.
    pub rise_ms: f32,
    /// How fast it takes the speed of the air, 1/s.
    pub drag: f32,
    /// The share of gravity it falls with and of the wind it takes.
    pub gravity: f32,
    pub wind: f32,
}

/// What burns: it sets what the exhaust looks like under load.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fuel {
    /// The colour of what comes out under load, how much of it shows at
    /// full load, and the load it begins at. A petrol engine has none.
    pub colour: Rgb,
    pub alpha: f32,
    pub from_load: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ExhaustDef {
    /// The end of the tailpipe and the way it points.
    pub pipe: Place,
    pub way: Xyz,
    /// How fast the gas leaves at idle and at full speed, m/s.
    pub speed_ms: (f32, f32),
    /// The engine speed that counts as full, rpm.
    pub full_rpm: f32,
    /// Quads a second at idle and at full speed.
    pub rate: (f32, f32),
    /// The haze of a warm engine.
    pub haze: Look,
    /// The white vapour of a cold one: shown in full with the coolant
    /// `cold_c.1` degrees or more below `cold_c.0`, or the air as far
    /// below `cold_air_c`.
    pub vapour: Look,
    pub cold_c: (f32, f32),
    pub cold_air_c: (f32, f32),
    /// The blue-grey smoke of a worn engine, at `WearState.smoke` 1 and
    /// full load; `smoke_idle` of it at no load.
    pub smoke: Look,
    pub smoke_idle: f32,
    pub fuel: Fuel,
    /// The puff of a start and of a foot put down: how many quads, and
    /// how fast the throttle must open (a second) and how long after
    /// the last one, seconds.
    pub puff: Look,
    pub puff_quads: u32,
    pub puff_opening: f32,
    pub puff_gap_s: f32,
    /// A backfire: the flash's size, colour, brightness and life, and
    /// the light it throws (lumens, metres, seconds). A diesel has none
    /// (handoff VT1b): it is left out.
    #[serde(default, deserialize_with = "present")]
    pub backfire: Option<Backfire>,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Backfire {
    pub flash_m: f32,
    pub colour: Rgb,
    pub brightness: f32,
    pub life_s: f32,
    pub lumens: f32,
    pub range_m: f32,
    pub puff_quads: u32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SteamDef {
    /// Where it comes out with the hood shut: the grille and the hood's
    /// edges.
    pub vents: Vec<Xyz>,
    /// Where it rises from with the hood open, and how many times as
    /// much there is then.
    pub open: Xyz,
    pub open_more: f32,
    /// The panel that is the hood.
    pub hood: String,
    /// Quads a second at `WearState.steam` 1.
    pub rate: f32,
    pub look: Look,
    /// The burst as it starts.
    pub burst_quads: u32,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Drip {
    pub at: Xyz,
    /// Drops a second, and the colour of the drop and of its stain.
    pub rate: f32,
    pub colour: Rgb,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LeaksDef {
    pub coolant: Drip,
    pub oil: Drip,
    /// One for each tank.
    pub fuel: Vec<Drip>,
    /// Metres across a drop, and the speed below which the vehicle is
    /// parked and its drips stain the ground, m/s.
    pub drop_m: f32,
    pub parked_ms: f32,
    /// A stain: metres across at first and at its largest, how much a
    /// drop adds to it, how much of it shows, and how many a vehicle
    /// keeps (the oldest is used again).
    pub stain_m: (f32, f32),
    pub stain_grow_m: f32,
    pub stain_alpha: f32,
    pub stains: usize,
    /// Metres a parked vehicle must move for a new stain.
    pub stain_apart_m: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PourDef {
    /// The can's spout is this far above the filler, metres; quads a
    /// second; metres across; and the colours.
    pub above_m: f32,
    pub rate: f32,
    pub width_m: f32,
    pub fuel_colour: Rgb,
    pub water_colour: Rgb,
    pub oil_colour: Rgb,
    pub alpha: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WheelsDef {
    /// Times what the ground's table says a wheel throws: a truck's
    /// wheel throws more.
    pub throw: f32,
    /// The share of that a wheel lifts by rolling in the track of one
    /// ahead of it on its own side (handoff VT1b): the first has taken
    /// the loose of the rut. What a sliding tread throws is its own.
    /// Left out, every wheel lifts the whole.
    #[serde(default = "whole")]
    pub follow: f32,
    /// How far behind the contact a rolling wheel lets go of what it
    /// lifts, as a share of its radius.
    pub behind: f32,
    /// A wheel's load over its load at rest above which it has landed
    /// hard, and the quads of the puff from under the body.
    pub landing_load: f32,
    pub landing_quads: u32,
    /// Sparks a second a metre a second, from a flat tyre and from a
    /// bare drum on tarmac.
    pub flat_sparks: f32,
    pub drum_sparks: f32,
    /// The puff of a tyre that bursts.
    pub burst_quads: u32,
    /// A blow (`ImpactTaken`): quads of dust for each km/h, at most
    /// `impact_most`; from `sparks_kmh` it is sparks as well.
    pub impact_quads: f32,
    pub impact_most: u32,
    pub sparks_kmh: f32,
    /// Fragments of a broken lamp.
    pub lamp_shards: u32,
    /// Half the body's width, height and length, about `body_at`: where
    /// a blow to a zone is shown.
    pub body_at: Xyz,
    pub body_half: Xyz,
    /// Skid marks: the slip over the tyre's peak from which a tyre
    /// leaves one, how fast its tread must slide (m/s), how much of the
    /// mark shows, the seconds it takes to fade and how far a wheel
    /// goes between two pieces of it, metres.
    pub skid_slip: f32,
    pub skid_slide_ms: f32,
    pub skid_alpha: f32,
    pub skid_fade_s: f32,
    pub skid_step_m: f32,
}

fn whole() -> f32 {
    1.0
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum LampKind {
    /// A headlamp, by its side: 0 left, 1 right.
    Head(usize),
    /// A tail lamp whose lens is the brake lamp as well: lit with the
    /// lights, brighter under braking.
    Tail,
    /// An indicator, left or right.
    TurnLeft,
    TurnRight,
    /// The kinds the trucks' lenses need (handoff VT1b). A lamp that is
    /// lit with the lights and takes no part in braking: a tail lamp
    /// with a brake lens of its own beside it, a roof or side marker.
    /// It has the tail lamp's glow, in its own colour if it names one.
    Marker,
    /// A brake lamp with a lens of its own: lit only under braking.
    Brake,
    /// A reversing lamp.
    Reverse,
    /// A fog lamp and a spot lamp, lit as `Cab.fog` and `Cab.spot` say
    /// (`controls.lamps.fog`, `.spot`). A fog lamp has a beam.
    Fog,
    Spot,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LampDef {
    pub kind: LampKind,
    /// The middle of the lens and the way it faces.
    pub at: Place,
    pub facing: Xyz,
    /// Its own colour, where it is not its kind's: an amber marker.
    #[serde(default, deserialize_with = "present")]
    pub colour: Option<Rgb>,
}

/// The glow of one kind of lamp, by its state.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Glow {
    pub colour: Rgb,
    /// How bright it is drawn (times the white of the picture before
    /// tone mapping), and metres across close by.
    pub brightness: f32,
    pub size_m: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GlowDef {
    pub dipped: Glow,
    pub main: Glow,
    pub tail: Glow,
    pub brake: Glow,
    pub turn: Glow,
    /// The lamps a vehicle may be without: reversing, fog and spot.
    #[serde(default, deserialize_with = "present")]
    pub reverse: Option<Glow>,
    #[serde(default, deserialize_with = "present")]
    pub fog: Option<Glow>,
    #[serde(default, deserialize_with = "present")]
    pub spot: Option<Glow>,
    /// The share of its brightness it has by day.
    pub day: f32,
    /// From far off a glow is never smaller than this many thousandths
    /// of its distance (a milliradian), so that it stays a point of
    /// light; and it is not drawn beyond `far_m`.
    pub least_mrad: f32,
    pub far_m: f32,
    /// It fades with the angle to the way the lens faces: full within
    /// `full_deg`, none beyond `none_deg`.
    pub full_deg: f32,
    pub none_deg: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BeamDef {
    /// The cone of a dipped and of a main beam: metres long, half angle
    /// in degrees, degrees below the level.
    pub dipped: (f32, f32, f32),
    pub main: (f32, f32, f32),
    /// The cone of a fog lamp, for a vehicle that has them: short, wide
    /// and low.
    #[serde(default, deserialize_with = "present")]
    pub fog_lamp: Option<(f32, f32, f32)>,
    pub colour: Rgb,
    /// How bright it is at the lamp with the air as thick as it gets;
    /// main beam is `main_more` times that.
    pub brightness: f32,
    pub main_more: f32,
    /// The share of its brightness it has by day.
    pub day: f32,
    /// Fog: nothing at this extinction (1/m: the clear air's haze) and
    /// everything at the second; the share of the beam it gives.
    pub fog: (f32, f32),
    pub fog_share: f32,
    /// Rain, mm/h: from and to, and its share.
    pub rain: (f32, f32),
    pub rain_share: f32,
    /// Dust: quads of dust and spray within the beam, from and to, and
    /// its share.
    pub dust: (f32, f32),
    pub dust_share: f32,
    /// Beams are drawn within this distance of the eye.
    pub far_m: f32,
}

/// One pane of glass, flat: its middle, the ways that are right and up
/// along it, and half its width and height.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pane {
    pub at: Xyz,
    pub right: Xyz,
    pub up: Xyz,
    /// The way it faces, out of the vehicle.
    pub out: Xyz,
    pub half: (f32, f32),
    /// The panel it is part of: it shows drops while that is shut.
    pub panel: Option<String>,
    /// The wipers' arms sweep this one (`chassis.controls.wipers`).
    pub wiped: bool,
    /// How much of the rain reaches it: 1 a windshield, less a side.
    pub catches: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GlassDef {
    pub panes: Vec<Pane>,
    /// A blade: from and to along its arm from the pivot, metres.
    pub blade_m: (f32, f32),
    /// The way each arm's blade lies along its pane with the arm at 0
    /// degrees, in the order of the wipers' arms: degrees round from the
    /// pane's right toward its up.
    pub blades_deg: Vec<f32>,
    /// Seconds for a dry pane to be full of drops in rain of
    /// `full_rate` mm/h; and for a wet one to dry when it is not
    /// raining.
    pub fill_s: f32,
    pub full_rate: f32,
    pub dry_s: f32,
    /// Drops on a square metre of glass that is full of them, and a
    /// drop's size, metres, least and most.
    pub drops_m2: f32,
    pub drop_m: (f32, f32),
    pub colour: Rgb,
    pub alpha: f32,
    /// How much the film of water on a wet part of a pane dulls what is
    /// seen through it, at its wettest.
    pub film_alpha: f32,
    /// A drop is drawn out upward by this many times its width for each
    /// m/s of road speed above `streak_from_ms`, at most `streak_most`.
    pub streak: f32,
    pub streak_from_ms: f32,
    pub streak_most: f32,
    /// The drops are drawn on the vehicle the eye is in or nearest to,
    /// within this distance.
    pub near_m: f32,
    /// Metres the drops stand off the glass.
    pub lift_m: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WetDef {
    /// The share of its colour a soaked surface loses (`Wettable`), by
    /// the material's name in the model; a material that is not named
    /// stays dry (the cab's inside, the lenses).
    pub materials: Vec<(String, f32)>,
    /// The materials whose meshes keep the rain off what is under them.
    pub cover: Vec<String>,
}

/// The `effects` block.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EffectsDef {
    /// Beyond this distance from the eye a vehicle has no effects but
    /// the glow of its lamps, metres.
    pub reach_m: f32,
    /// With more vehicles than this within reach, each makes less: this
    /// many over how many there are.
    pub crowd: f32,
    pub exhaust: ExhaustDef,
    pub steam: SteamDef,
    pub leaks: LeaksDef,
    pub pour: PourDef,
    pub wheels: WheelsDef,
    pub lamps: Vec<LampDef>,
    pub glow: GlowDef,
    pub beam: BeamDef,
    pub glass: GlassDef,
    pub wet: WetDef,
    /// The cab as a box in the vehicle's frame, least and most corner:
    /// nothing that drifts into it is drawn for an eye inside it. Left
    /// out, it is the sound's (`audio.cabin`), where there is one.
    #[serde(default, deserialize_with = "present")]
    pub cabin: Option<(Xyz, Xyz)>,
}

impl Look {
    fn check(&self, what: &str) -> Result<(), String> {
        let ordered = |pair: (f32, f32)| pair.0 >= 0.0 && pair.1 >= pair.0;
        if !(self.life_s.0 > 0.0 && ordered(self.life_s) && ordered(self.speed_ms)) {
            return Err(format!(
                "effects: {what}: lives and speeds run from least to most"
            ));
        }
        if !(0.0..=1.0).contains(&self.alpha) || self.size_m.0 < 0.0 || self.size_m.1 < 0.0 {
            return Err(format!(
                "effects: {what}: alpha is 0 to 1 and sizes are not negative"
            ));
        }
        Ok(())
    }
}

impl EffectsDef {
    /// The point a lamp or a pipe is at, in the vehicle's frame.
    pub fn point(def: &VehicleDef, place: &Place) -> Vec3 {
        def.sound_place(place, default())
    }

    /// The cab's box, least and most corner: its own, or the sound's.
    pub fn cab_box(&self, def: &VehicleDef) -> Option<(Vec3, Vec3)> {
        self.cabin
            .map(|(least, most)| (vec3(least), vec3(most)))
            .or_else(|| {
                def.audio
                    .as_ref()
                    .map(|audio| (Vec3::from(audio.cabin.min), Vec3::from(audio.cabin.max)))
            })
    }
}

impl Pane {
    pub fn at(&self) -> Vec3 {
        vec3(self.at)
    }

    pub fn right(&self) -> Vec3 {
        vec3(self.right).normalize_or(Vec3::X)
    }

    pub fn up(&self) -> Vec3 {
        vec3(self.up).normalize_or(Vec3::Y)
    }

    pub fn out(&self) -> Vec3 {
        vec3(self.out).normalize_or(Vec3::Z)
    }
}

impl VehicleDef {
    /// The `effects` block holds together.
    pub(super) fn check_effects(&self) -> Result<(), String> {
        let Some(effects) = &self.effects else {
            return Ok(());
        };
        let placed = |place: &Place, what: &str| match place {
            Place::Node(name) if !self.model.has(name) => {
                Err(format!("effects: {what}: no node `{name}`"))
            }
            Place::Node(_) | Place::At(..) => Ok(()),
            _ => Err(format!("effects: {what}: a node or a point")),
        };
        if effects.reach_m <= 0.0 || effects.crowd < 1.0 {
            return Err("effects: reach_m is above zero and crowd at least 1".into());
        }
        let exhaust = &effects.exhaust;
        placed(&exhaust.pipe, "exhaust.pipe")?;
        for (look, what) in [
            (&exhaust.haze, "exhaust.haze"),
            (&exhaust.vapour, "exhaust.vapour"),
            (&exhaust.smoke, "exhaust.smoke"),
            (&exhaust.puff, "exhaust.puff"),
            (&effects.steam.look, "steam.look"),
        ] {
            look.check(what)?;
        }
        if exhaust.full_rpm <= 0.0 || exhaust.cold_c.1 <= 0.0 || exhaust.cold_air_c.1 <= 0.0 {
            return Err("effects: exhaust: full_rpm and the cold ranges are above zero".into());
        }
        if effects.steam.vents.is_empty() {
            return Err("effects: steam: at least one vent".into());
        }
        if self.panel(&effects.steam.hood).is_none() {
            return Err(format!("effects: steam: no panel `{}`", effects.steam.hood));
        }
        if effects.leaks.fuel.is_empty() {
            return Err("effects: leaks: a fuel drip for each tank".into());
        }
        let wheels = &effects.wheels;
        if wheels.skid_fade_s <= 0.0 || wheels.skid_step_m <= 0.0 || wheels.landing_load <= 1.0 {
            return Err(
                "effects: wheels: skid_fade_s, skid_step_m above zero, landing_load above 1".into(),
            );
        }
        if !(0.0..=1.0).contains(&wheels.follow) || wheels.throw < 0.0 {
            return Err("effects: wheels: follow is 0 to 1, throw not negative".into());
        }
        for lamp in &effects.lamps {
            placed(&lamp.at, "lamps")?;
            if vec3(lamp.facing).length_squared() < 1e-6 {
                return Err("effects: lamps: a lamp faces some way".into());
            }
            if let LampKind::Head(side) = lamp.kind
                && side > 1
            {
                return Err("effects: lamps: a headlamp is on side 0 or 1".into());
            }
            let glows = match lamp.kind {
                LampKind::Reverse => effects.glow.reverse.is_some(),
                LampKind::Fog => effects.glow.fog.is_some(),
                LampKind::Spot => effects.glow.spot.is_some(),
                _ => true,
            };
            if !glows {
                return Err(format!(
                    "effects: lamps: {:?} has no glow in `glow`",
                    lamp.kind
                ));
            }
        }
        let glow = &effects.glow;
        if glow.none_deg <= glow.full_deg || glow.far_m <= 0.0 {
            return Err("effects: glow: none_deg is beyond full_deg, far_m above zero".into());
        }
        let beam = &effects.beam;
        for (range, what) in [(beam.fog, "fog"), (beam.rain, "rain"), (beam.dust, "dust")] {
            if range.1 <= range.0 {
                return Err(format!("effects: beam.{what}: from less to more"));
            }
        }
        let glass = &effects.glass;
        if glass.fill_s <= 0.0 || glass.dry_s <= 0.0 || glass.full_rate <= 0.0 {
            return Err("effects: glass: fill_s, dry_s and full_rate are above zero".into());
        }
        if let Some(chassis) = &self.chassis
            && glass.panes.iter().any(|pane| pane.wiped)
            && glass.blades_deg.len() != chassis.controls.wipers.arms.len()
        {
            return Err("effects: glass: blades_deg has an angle for each wiper arm".into());
        }
        if let Some((least, most)) = effects.cabin
            && !vec3(most).cmpgt(vec3(least)).all()
        {
            return Err("effects: cabin: from its least corner to its most".into());
        }
        for pane in &glass.panes {
            if pane.half.0 <= 0.0 || pane.half.1 <= 0.0 {
                return Err("effects: glass: a pane has a size".into());
            }
            if let Some(panel) = &pane.panel
                && self.panel(panel).is_none()
            {
                return Err(format!("effects: glass: no panel `{panel}`"));
            }
        }
        Ok(())
    }
}

pub(crate) fn xyz(point: Xyz) -> Vec3 {
    vec3(point)
}
