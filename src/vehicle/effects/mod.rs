/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a vehicle leaves in the air and on the ground (handoff V10):
//! exhaust, steam and drips, what its wheels throw up, the glow and the
//! beams of its lamps, and rain on its glass. Every one of them is made
//! from state and messages the vehicle already has; nothing here changes
//! how it drives.
//!
//! It is written against `crate::effects` (the pooled quads the weapons'
//! effects built) with pools, sheets and meshes of its own. What a
//! vehicle has is its definition's `effects` block
//! (`definition::effects`); what each kind of ground throws, and the
//! sizes of the pools, are in `assets/data/vehicle_effects.ron`. Nothing
//! here names a vehicle.
//!
//! - [`exhaust`]: the haze, the vapour of a cold engine, the smoke of a
//!   worn one, the puffs and the backfire.
//! - [`steam`]: steam, drips and their stains, the stream of a can.
//! - [`wheels`]: dust, spray, clods, stones, sparks and skid marks.
//! - [`lamps`]: the glow of the lenses and the beams in thick air.
//! - [`glass`]: how wet each pane is, and the wipers.
//! - [`wet`]: a wet body, and the hull as cover from the rain.
//! - [`draw`]: the meshes.

pub mod draw;
pub mod exhaust;
pub mod glass;
pub mod lamps;
pub mod panes;
pub mod sheet;
pub mod steam;
#[cfg(test)]
mod tests;
pub mod wet;
pub mod wheels;

use avian3d::prelude::LinearVelocity;
use bevy::{ecs::system::SystemParam, prelude::*};
use serde::Deserialize;

use super::{
    Vehicle,
    access::panels::Panels,
    controls::cab::Cab,
    definition::{
        Definitions, VehicleDef,
        effects::{EffectsDef, Look},
    },
    dynamics::RunningGear,
    lod::LevelSystems,
    parts::{Parts, PartsState},
    powertrain::EngineState,
    wear::WearState,
};
use crate::{
    core::tiered_textures::on_disk,
    effects::{
        pool::{Dice, Frames, Particle, Pool},
        rgb,
        sheet::dust,
    },
    render::MainCamera,
    world::terrain::Surface,
};

const TUNING_FILE: &str = "data/vehicle_effects.ron";

/// Metres a second squared.
pub const GRAVITY: f32 = 9.81;

/// Each effect there is: what is switched, counted and shown by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum Kind {
    /// The exhaust of a warm engine.
    Haze,
    /// The white vapour of a cold one.
    Vapour,
    /// The smoke of a worn engine or a choke left out.
    Smoke,
    /// What the fuel puts out under load.
    Soot,
    /// The puff of a start or of a foot put down.
    Puff,
    Backfire,
    Steam,
    Drip,
    Stain,
    Pour,
    Dust,
    Spray,
    Stones,
    Clods,
    GrassBits,
    TyreSmoke,
    /// The bow wave of a wheel in water.
    Wave,
    /// A wheel going into water.
    Splash,
    Sparks,
    /// Dust from under the body on a hard landing.
    Landing,
    /// A tyre that bursts.
    Burst,
    /// A blow to the body.
    Impact,
    /// Fragments of a broken lamp.
    Glass,
    Skid,
    LensGlow,
    Beam,
    /// Rain on the glass.
    Drops,
}

impl Kind {
    pub const ALL: [Self; 27] = [
        Self::Haze,
        Self::Vapour,
        Self::Smoke,
        Self::Soot,
        Self::Puff,
        Self::Backfire,
        Self::Steam,
        Self::Drip,
        Self::Stain,
        Self::Pour,
        Self::Dust,
        Self::Spray,
        Self::Stones,
        Self::Clods,
        Self::GrassBits,
        Self::TyreSmoke,
        Self::Wave,
        Self::Splash,
        Self::Sparks,
        Self::Landing,
        Self::Burst,
        Self::Impact,
        Self::Glass,
        Self::Skid,
        Self::LensGlow,
        Self::Beam,
        Self::Drops,
    ];
    pub const COUNT: usize = Self::ALL.len();

    pub fn index(self) -> usize {
        self as usize
    }

    /// What a quad of this kind is marked with in its pool.
    pub fn tag(self) -> u8 {
        self as u8 + 1
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Haze => "Exhaust haze",
            Self::Vapour => "Exhaust vapour",
            Self::Smoke => "Exhaust smoke",
            Self::Soot => "Exhaust under load",
            Self::Puff => "Exhaust puff",
            Self::Backfire => "Backfire",
            Self::Steam => "Steam",
            Self::Drip => "Drips",
            Self::Stain => "Stains",
            Self::Pour => "Pouring",
            Self::Dust => "Dust",
            Self::Spray => "Spray",
            Self::Stones => "Stones",
            Self::Clods => "Clods",
            Self::GrassBits => "Grass",
            Self::TyreSmoke => "Tyre smoke",
            Self::Wave => "Bow wave",
            Self::Splash => "Splash",
            Self::Sparks => "Sparks",
            Self::Landing => "Landing dust",
            Self::Burst => "Tyre burst",
            Self::Impact => "Impact",
            Self::Glass => "Lamp glass",
            Self::Skid => "Skid marks",
            Self::LensGlow => "Lens glow",
            Self::Beam => "Beams",
            Self::Drops => "Rain on glass",
        }
    }

    /// Dust and spray in the air, which a beam shows up in.
    pub fn hangs(self) -> bool {
        matches!(self, Self::Dust | Self::Spray | Self::Landing | Self::Wave)
    }
}

/// What a quad is cut from: which cells of the lit sheet it shows, and
/// whether it drifts or is thrown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Form {
    Smoke,
    Puff,
    Clod,
    Chip,
    Splinter,
    Shard,
    Drop,
}

impl Form {
    /// Thrown, and falls: it does not come in softly or open out.
    pub fn thrown(self) -> bool {
        !matches!(self, Self::Smoke | Self::Puff)
    }
}

/// The most there can be at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Quads on the sheet that is drawn added (sparks, the backfire).
    pub glow: usize,
    /// Quads on the lit sheet (smoke, dust, spray, bits).
    pub dust: usize,
    /// Lights of a backfire.
    pub lights: usize,
    /// Stains on the ground, and pieces of skid mark.
    pub stains: usize,
    pub skids: usize,
    /// Lens glows, beams and their sides, and drops on glass.
    pub lamps: usize,
    pub beams: usize,
    pub beam_sides: usize,
    pub drops: usize,
}

/// One thing a wheel throws on one kind of ground.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Throw {
    pub what: Kind,
    pub form: Form,
    /// Quads a second for each m/s of road speed above `from_kmh`.
    pub rolling: f32,
    pub from_kmh: f32,
    /// Quads a second for each m/s the tread slides over the ground
    /// above `slide_from_ms`.
    pub sliding: f32,
    pub slide_from_ms: f32,
    /// Quads a second at the most, a wheel.
    pub most: f32,
    /// The share of the vehicle's speed what a rolling wheel lifts
    /// keeps, and how steeply it goes up (1 is 45 degrees).
    pub carried: f32,
    pub up: f32,
    pub look: Look,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ground {
    pub dry: Vec<Throw>,
    pub wet: Vec<Throw>,
    /// How much dust a hard landing or a blow raises here dry, 0 to 1,
    /// and its colour.
    pub dust: f32,
    pub dust_colour: crate::effects::Rgb,
}

/// What each kind of ground throws.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grounds {
    pub tarmac: Ground,
    pub gravel: Ground,
    pub grass: Ground,
    pub mud: Ground,
    pub sand: Ground,
    pub snow: Ground,
}

impl Grounds {
    /// The ground of a surface; water has its bed's, which tyres are
    /// told, so it has none of its own and takes mud's.
    pub fn of(&self, surface: Surface) -> &Ground {
        match surface {
            Surface::Tarmac => &self.tarmac,
            Surface::Gravel => &self.gravel,
            Surface::Grass => &self.grass,
            Surface::Mud | Surface::Water => &self.mud,
            Surface::Sand => &self.sand,
            Surface::Snow => &self.snow,
        }
    }
}

/// A wheel in water.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaterTuning {
    /// Metres deep from which a wheel is in water, and at which the
    /// wave is at its full size.
    pub from_m: f32,
    pub full_m: f32,
    /// The bow wave: quads a second for each m/s, at most `wave_most`.
    pub wave: f32,
    pub wave_most: f32,
    pub wave_look: Look,
    /// The splash of going in: quads for each m/s, at most
    /// `splash_most`, above `splash_from_ms`.
    pub splash: f32,
    pub splash_most: u32,
    pub splash_from_ms: f32,
    pub splash_look: Look,
}

/// `vehicle_effects.ron`.
#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tuning {
    pub limits: Limits,
    /// The wetness of the ground (0 to 1) from which the wet column
    /// begins to take over from the dry one, and at which it has.
    pub wet: (f32, f32),
    pub grounds: Grounds,
    pub water: WaterTuning,
    pub sparks: Look,
    pub shards: Look,
    /// Dust from under the body and from a blow; its colour is the
    /// ground's.
    pub landing: Look,
    pub impact: Look,
    pub burst: Look,
    pub drip: Look,
}

impl Tuning {
    pub fn load() -> Self {
        let path = on_disk(TUNING_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        let limits = &tuning.limits;
        // A mesh of quads is indexed by sixteen bits.
        let most = [
            limits.glow,
            limits.dust,
            limits.stains + limits.skids,
            limits.lamps + limits.beams * limits.beam_sides,
            limits.drops,
        ];
        assert!(
            most.into_iter().all(|quads| quads <= 16_000),
            "{TUNING_FILE}: a mesh has at most 16000 quads"
        );
        assert!(
            tuning.wet.1 > tuning.wet.0 && tuning.water.full_m > tuning.water.from_m,
            "{TUNING_FILE}: ranges run from less to more"
        );
        tuning
    }

    /// The data file as it is in the repository, for tests.
    #[cfg(test)]
    pub fn from_repository() -> Self {
        Self::parse(
            include_str!("../../../assets/data/vehicle_effects.ron"),
            TUNING_FILE,
        )
    }

    /// How much of the wet column a ground this wet has, 0 to 1.
    pub fn wet_share(&self, wetness: f32) -> f32 {
        smooth(self.wet.0, self.wet.1, wetness)
    }
}

/// 0 at `from`, 1 at `to`, smooth between.
pub fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Which effects are on (the Effects page).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switches(pub [bool; Kind::COUNT]);

impl Default for Switches {
    fn default() -> Self {
        Self([true; Kind::COUNT])
    }
}

impl Switches {
    pub fn on(&self, kind: Kind) -> bool {
        self.0[kind.index()]
    }
}

/// What was asked of the pools since the game started, and how strong
/// each effect was in the last frame, by kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Asked {
    pub quads: [u32; Kind::COUNT],
    pub strength: [f32; Kind::COUNT],
}

impl Default for Asked {
    fn default() -> Self {
        Self {
            quads: [0; Kind::COUNT],
            strength: [0.0; Kind::COUNT],
        }
    }
}

impl Asked {
    pub fn of(&self, kind: Kind) -> u32 {
        self.quads[kind.index()]
    }

    /// The kinds anything was asked of.
    #[cfg(test)]
    pub fn kinds(&self) -> Vec<Kind> {
        Kind::ALL
            .into_iter()
            .filter(|kind| self.of(*kind) > 0)
            .collect()
    }
}

/// States the Effects page holds every vehicle in, whatever it is
/// really doing.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Forced {
    pub cold: bool,
    pub smoke: Option<f32>,
    pub steam: Option<f32>,
    /// Coolant, oil, fuel.
    pub leaks: [bool; 3],
    /// The ground under every wheel, and how wet it is.
    pub ground: Option<(Surface, f32)>,
    /// Rain on the glass, mm/h.
    pub rain: Option<f32>,
    /// The glow of the fog lamps and of the spot lamps, and the fog
    /// lamps' beams, whatever their switches say: nothing switches them
    /// yet (handoff VT1b). Their lenses stay as the cab has them.
    pub fog: bool,
    pub spot: bool,
}

/// The air the effects are in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Air {
    /// m/s, in the world.
    pub wind: Vec3,
    /// mm/h.
    pub rain: f32,
    /// Degrees Celsius.
    pub temperature: f32,
    /// What the fog and the haze take out of light at the ground, 1/m.
    pub extinction: f32,
    /// 0 in daylight, 1 at night.
    pub night: f32,
}

/// The air as the game has it; still, dry, mild and clear where a part
/// of it is missing (a test).
#[derive(SystemParam)]
pub struct Sky<'w> {
    wind: Option<Res<'w, crate::world::wind::Wind>>,
    rain: Option<Res<'w, crate::weather::precipitation::Rain>>,
    weather: Option<Res<'w, crate::weather::WeatherState>>,
    fog: Option<Res<'w, crate::sky::FogState>>,
    sun: Option<Res<'w, crate::sky::SkyState>>,
    still: Option<Res<'w, StillAir>>,
}

/// An air put in place of the game's (tests).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct StillAir(pub Air);

impl Sky<'_> {
    pub fn air(&self, height: f32) -> Air {
        if let Some(still) = &self.still {
            return still.0;
        }
        Air {
            wind: self.wind.as_ref().map_or(Vec3::ZERO, |wind| {
                let over = wind.velocity();
                Vec3::new(over.x, 0.0, over.y)
            }),
            rain: self.rain.as_ref().map_or(0.0, |rain| rain.rate),
            temperature: self
                .weather
                .as_ref()
                .map_or(10.0, |weather| weather.temperature),
            extinction: self
                .fog
                .as_ref()
                .filter(|fog| fog.enabled)
                .map_or(0.0, |fog| fog.extinction_at(height)),
            night: self.sun.as_ref().map_or(1.0, |sun| {
                crate::sky::mesopic(crate::sky::ground_illuminance(sun))
            }),
        }
    }
}

/// A stain a drip has left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stain {
    pub owner: Entity,
    pub at: Vec3,
    pub normal: Vec3,
    pub roll: f32,
    pub size: f32,
    pub colour: Vec3,
    pub alpha: f32,
    pub cell: u8,
    /// When it was last added to, seconds.
    pub at_s: f32,
}

/// One piece of a skid mark: its four corners on the ground, and when
/// it was laid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkidPiece {
    pub corners: [Vec3; 4],
    pub normal: Vec3,
    pub at_s: f32,
    pub alpha: f32,
    pub fade_s: f32,
}

/// The glow of one lens for this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flare {
    /// In the world.
    pub at: Vec3,
    pub size: f32,
    pub colour: Vec3,
}

/// One beam for this frame, in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    pub from: Vec3,
    pub way: Vec3,
    pub long: f32,
    /// The tangent of its half angle.
    pub spread: f32,
    pub colour: Vec3,
}

/// One drop, or the film of one part of a pane, for this frame: in its
/// vehicle's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassQuad {
    pub vehicle: Entity,
    pub at: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub out: Vec3,
    pub cell: u8,
    pub colour: [f32; 4],
}

/// The live quads of the vehicles' effects, and what the frame draws
/// besides them.
#[derive(Resource, Debug)]
pub struct VehicleEffects {
    pub glow: Pool,
    pub dust: Pool,
    pub dice: Dice,
    pub asked: Asked,
    pub stains: Vec<Stain>,
    pub skids: Vec<SkidPiece>,
    next_skid: usize,
    pub marks_changed: bool,
    pub flares: Vec<Flare>,
    pub cones: Vec<Cone>,
    pub glass: Vec<GlassQuad>,
    /// Backfires that want a light: where, and how bright and far.
    pub flashes: Vec<(Vec3, f32, f32, Vec3)>,
    limits: Limits,
}

impl VehicleEffects {
    pub fn new(limits: &Limits) -> Self {
        Self {
            glow: Pool::new(limits.glow),
            dust: Pool::new(limits.dust),
            dice: Dice::new(0x0469),
            asked: Asked::default(),
            stains: Vec::new(),
            skids: Vec::new(),
            next_skid: 0,
            marks_changed: false,
            flares: Vec::new(),
            cones: Vec::new(),
            glass: Vec::new(),
            flashes: Vec::new(),
            limits: *limits,
        }
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// The pools, to make effects into.
    pub fn emit<'a>(&'a mut self, on: &'a Switches) -> Emit<'a> {
        Emit {
            glow: &mut self.glow,
            dust: &mut self.dust,
            dice: &mut self.dice,
            asked: &mut self.asked,
            on,
        }
    }

    /// Lays a piece of skid mark; the oldest gives its place when there
    /// are as many as there may be.
    pub fn skid(&mut self, piece: SkidPiece) {
        if self.limits.skids == 0 {
            return;
        }
        if self.skids.len() < self.limits.skids {
            self.skids.push(piece);
        } else {
            self.skids[self.next_skid] = piece;
        }
        self.next_skid = (self.next_skid + 1) % self.limits.skids;
        self.marks_changed = true;
    }

    /// How many live quads each kind has.
    pub fn live(&self) -> [usize; Kind::COUNT] {
        let mut live = [0; Kind::COUNT];
        for particle in self.glow.live().iter().chain(self.dust.live()) {
            if let Some(count) = live.get_mut(usize::from(particle.tag).wrapping_sub(1)) {
                *count += 1;
            }
        }
        live[Kind::Stain.index()] = self.stains.len();
        live[Kind::Skid.index()] = self.skids.len();
        live[Kind::LensGlow.index()] = self.flares.len();
        live[Kind::Beam.index()] = self.cones.len();
        live[Kind::Drops.index()] = self.glass.len();
        live
    }
}

/// The pools, the dice and the count of what is asked, as an effect is
/// handed them.
pub struct Emit<'a> {
    pub glow: &'a mut Pool,
    pub dust: &'a mut Pool,
    pub dice: &'a mut Dice,
    pub asked: &'a mut Asked,
    pub on: &'a Switches,
}

impl Emit<'_> {
    /// Adds a quad to the lit sheet, if its kind is on.
    pub fn dust(&mut self, kind: Kind, mut particle: Particle) {
        if !self.on.on(kind) {
            return;
        }
        particle.tag = kind.tag();
        self.asked.quads[kind.index()] += 1;
        self.dust.add(particle);
    }

    /// Adds a quad to the sheet that is drawn added, if its kind is on.
    pub fn glow(&mut self, kind: Kind, mut particle: Particle) {
        if !self.on.on(kind) {
            return;
        }
        particle.tag = kind.tag();
        self.asked.quads[kind.index()] += 1;
        self.glow.add(particle);
    }

    /// Says how strong an effect is now, for the Effects page.
    pub fn strength(&mut self, kind: Kind, strength: f32) {
        let slot = &mut self.asked.strength[kind.index()];
        *slot = slot.max(strength);
    }
}

/// How many quads a stream of `rate` a second is due in `dt` seconds;
/// what is left over is kept in `carry`. Never more than eight a frame.
pub fn due(carry: &mut f32, rate: f32, dt: f32) -> u32 {
    if rate <= 0.0 {
        return 0;
    }
    *carry += rate * dt;
    let whole = carry.floor();
    *carry -= whole;
    (whole as u32).min(8)
}

/// A quad of `look`, cut as `form`, sent from `at` along `way` in air
/// or on a body that moves at `carried`.
pub fn quad(
    look: &Look,
    form: Form,
    at: Vec3,
    way: Vec3,
    carried: Vec3,
    dice: &mut Dice,
) -> Particle {
    let cells = match form {
        Form::Smoke => dust::SMOKE,
        Form::Puff => dust::PUFF,
        Form::Clod => dust::CLOD,
        Form::Chip => dust::CHIP,
        Form::Splinter => dust::SPLINTER,
        Form::Shard => dust::SHARD,
        Form::Drop => sheet::dust::DROP,
    };
    let frames = match form {
        Form::Smoke => Frames {
            first: cells.first + dice.pick(cells.count / dust::SMOKE_FRAMES) * dust::SMOKE_FRAMES,
            frames: dust::SMOKE_FRAMES,
        },
        _ => Frames {
            first: cells.first + dice.pick(cells.count),
            frames: 1,
        },
    };
    let thrown = form.thrown();
    let way = dice.cone(way.normalize_or(Vec3::Y), look.spread_deg.to_radians());
    Particle {
        at,
        velocity: carried + way * dice.between(look.speed_ms),
        life: dice.between(look.life_s),
        size: (look.size_m.0, look.size_m.1 * dice.about(0.2)),
        roll: dice.roll() * std::f32::consts::TAU,
        spin: (dice.roll() - 0.5) * if thrown { 20.0 } else { 0.8 },
        colour: rgb(look.colour) * dice.about(0.08),
        alpha: look.alpha,
        fade_in: if thrown { 0.0 } else { 0.08 },
        fade: if thrown { 0.3 } else { 1.5 },
        frames,
        drag: look.drag,
        // What rises keeps rising against the drag: its air is warm.
        gravity: GRAVITY * look.gravity - look.rise_ms * look.drag,
        wind: look.wind,
        ..default()
    }
}

/// What the effects keep of one vehicle from frame to frame.
#[derive(Component, Clone, Debug, Default)]
pub struct EffectsState {
    /// Metres from the eye, and whether it is within its reach.
    pub distance: f32,
    pub within: bool,
    /// The one the eye is in or nearest to.
    pub nearest: bool,
    /// What is left over of each stream.
    pub carry: [f32; Kind::COUNT],
    pub throttle_was: f32,
    pub puff_wait: f32,
    pub wheels: Vec<wheels::WheelKept>,
    /// What is left over of each leak's drips: coolant, oil, fuel.
    pub drips: [f32; 3],
    pub pouring: Option<super::definition::parts::Reservoir>,
    pub glass: glass::Coverage,
}

/// What the frame has for every vehicle: who looks from where, and how
/// much each vehicle may make.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Scene {
    pub eye: Vec3,
    /// How much of what the data says each vehicle makes, 0 to 1: less
    /// with many of them.
    pub scale: f32,
    /// Vehicles within their reach.
    pub within: usize,
}

/// One vehicle as the effects read it.
pub type Seen<'a> = (
    Entity,
    &'a Vehicle,
    &'a GlobalTransform,
    Option<&'a LinearVelocity>,
    &'a RunningGear,
    Option<&'a EngineState>,
    Option<&'a WearState>,
    Option<&'a Cab>,
    Option<&'a Panels>,
    Option<&'a PartsState>,
    Option<&'a Parts>,
);

/// A vehicle's block and its state, or nothing for one without.
pub fn block<'a>(
    defs: &'a Definitions,
    vehicle: &Vehicle,
) -> Option<(&'a VehicleDef, &'a EffectsDef)> {
    let def = defs.get(vehicle.def);
    def.effects.as_ref().map(|effects| (def, effects))
}

/// The vehicle's speed in the world: its body's, or along its nose at
/// its road speed where it has no body (a test).
pub fn velocity(
    placed: &GlobalTransform,
    moving: Option<&LinearVelocity>,
    gear: &RunningGear,
) -> Vec3 {
    moving.map_or_else(|| placed.forward() * gear.speed, |moving| moving.0)
}

/// The eye for a world without a camera (tests).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct EyeAt(pub Option<Vec3>);

/// Gives each vehicle with a block its state, and works out who is
/// within reach and how much each may make.
fn watch(
    mut commands: Commands,
    defs: Res<Definitions>,
    (camera, eye): (
        Query<&GlobalTransform, With<MainCamera>>,
        Option<Res<EyeAt>>,
    ),
    mut scene: ResMut<Scene>,
    mut effects: ResMut<VehicleEffects>,
    mut vehicles: Query<(
        Entity,
        &Vehicle,
        &GlobalTransform,
        Option<&mut EffectsState>,
    )>,
) {
    let eye = eye
        .and_then(|eye| eye.0)
        .or_else(|| camera.iter().next().map(GlobalTransform::translation))
        .unwrap_or(Vec3::ZERO);
    effects.asked.strength = [0.0; Kind::COUNT];
    let mut within = 0;
    let mut crowd = f32::MAX;
    let mut nearest: Option<(Entity, f32)> = None;
    for (entity, vehicle, placed, state) in &mut vehicles {
        let Some((_, block)) = block(&defs, vehicle) else {
            continue;
        };
        let Some(mut state) = state else {
            commands.entity(entity).insert(EffectsState::default());
            continue;
        };
        state.distance = placed.translation().distance(eye);
        state.within = state.distance <= block.reach_m;
        state.nearest = false;
        if state.within {
            within += 1;
            crowd = crowd.min(block.crowd);
        }
        if nearest.is_none_or(|(_, least)| state.distance < least) {
            nearest = Some((entity, state.distance));
        }
    }
    if let Some((entity, _)) = nearest
        && let Ok((.., Some(mut state))) = vehicles.get_mut(entity)
    {
        state.nearest = true;
    }
    let next = Scene {
        eye,
        scale: if within == 0 {
            1.0
        } else {
            (crowd / within as f32).min(1.0)
        },
        within,
    };
    if *scene != next {
        *scene = next;
    }
}

/// Moves the quads on by the frame, in the wind there is.
fn step(time: Res<Time>, sky: Sky, mut effects: ResMut<VehicleEffects>) {
    let dt = time.delta_secs();
    if dt <= 0.0 || (effects.glow.live().is_empty() && effects.dust.live().is_empty()) {
        return;
    }
    let wind = sky.air(0.0).wind;
    effects.glow.step(dt, wind);
    effects.dust.step(dt, wind);
}

/// Nothing is drawn inside the cab: what has drifted into the cab the
/// eye is in is taken out.
fn keep_out_of_the_cab(
    defs: Res<Definitions>,
    scene: Res<Scene>,
    mut effects: ResMut<VehicleEffects>,
    vehicles: Query<(&Vehicle, &GlobalTransform, &EffectsState)>,
) {
    if effects.dust.live().is_empty() {
        return;
    }
    for (vehicle, placed, state) in &vehicles {
        if !state.nearest {
            continue;
        }
        let def = defs.get(vehicle.def);
        let Some((least, most)) = def
            .effects
            .as_ref()
            .and_then(|effects| effects.cab_box(def))
        else {
            continue;
        };
        let own = placed.affine().inverse();
        let inside = |point: Vec3| point.cmpge(least).all() && point.cmple(most).all();
        if !inside(own.transform_point3(scene.eye)) {
            continue;
        }
        effects.dust.retain(|particle| {
            particle.anchor.is_some() || !inside(own.transform_point3(particle.at))
        });
    }
}

/// The effects are made here, in `Update`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VehicleEffectSystems;

/// Everything but the meshes and the lights: what the tests run.
pub(crate) fn build_logic(app: &mut App, tuning: Tuning) {
    app.insert_resource(VehicleEffects::new(&tuning.limits))
        .insert_resource(tuning)
        .init_resource::<Switches>()
        .init_resource::<Forced>()
        .init_resource::<Scene>()
        .add_message::<super::powertrain::EngineStarted>()
        .add_message::<super::powertrain::Backfire>()
        .add_message::<super::wear::SteamStarted>()
        .add_message::<super::wear::TyrePunctured>()
        .add_message::<super::wear::ImpactTaken>()
        .add_message::<super::wear::LampBroken>()
        .add_message::<super::parts::PourStarted>()
        .add_message::<super::parts::PourStopped>()
        .add_systems(
            Update,
            (
                watch,
                (
                    exhaust::run,
                    steam::run,
                    wheels::run,
                    exhaust::said,
                    steam::said,
                    wheels::said,
                ),
                step,
                keep_out_of_the_cab,
                lamps::run,
                glass::run,
            )
                .chain()
                .in_set(VehicleEffectSystems)
                .after(LevelSystems)
                .run_if(resource_exists::<Definitions>),
        );
}

pub(super) fn build(app: &mut App) {
    build_logic(app, Tuning::load());
    app.configure_sets(
        Update,
        VehicleEffectSystems
            .after(crate::world::wind::WindSystems)
            .after(crate::weather::WeatherSystems::Precipitation),
    )
    .add_systems(Startup, draw::setup)
    .add_systems(
        Update,
        (
            wet::mark,
            draw::flash,
            (panes::spawn, panes::follow).chain(),
        )
            .after(VehicleEffectSystems)
            .run_if(resource_exists::<Definitions>),
    )
    .add_systems(
        PostUpdate,
        draw::draw.after(bevy::transform::TransformSystems::Propagate),
    );
}
