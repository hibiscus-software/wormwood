/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a shot and a bullet's strike look like (handoff W5): the flash
//! at the muzzle and the light it throws, the smoke from the muzzle and
//! the ejection port, and what a struck surface throws and keeps.
//!
//! It is one small pooled particle system: textured quads with a life,
//! a velocity and frames on a sheet ([`pool`]), never more than the
//! pool holds, drawn as one mesh a sheet ([`draw`]). The sheets are
//! Cody's own, from files ([`file`], checked against the grid by
//! [`grid`]); without a file its stand-in is made at startup
//! ([`sheet`]). [`muzzle`] makes the flash,
//! the light and the smoke of a `ShotFired`; [`impact`] the dust, the
//! bits, the sparks and the hole of a `BulletImpact`; [`heat`] the smoke
//! and the glow of a weapon that is hot (handoff W6). Every size and
//! brightness is data (`assets/data/weapon_effects.ron`, and
//! `weapon_wear.ron` for what heat looks like).

pub mod draw;
pub mod file;
#[cfg(test)]
pub mod grid;
pub mod heat;
pub mod impact;
pub mod muzzle;
pub mod pool;
pub mod sheet;

use std::collections::HashMap;

use bevy::prelude::*;
use serde::Deserialize;

use crate::{
    core::tiered_textures::on_disk, inventory::Definitions, inventory::instance::ItemId,
    physics::Material,
};
use pool::{Dice, Pool};

const EFFECTS_FILE: &str = "data/weapon_effects.ron";

/// A linear colour.
pub type Rgb = (f32, f32, f32);

pub(crate) fn rgb(colour: Rgb) -> Vec3 {
    Vec3::new(colour.0, colour.1, colour.2)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub glow: usize,
    pub dust: usize,
    pub lights: usize,
    pub marks: usize,
}

/// The flash of one muzzle: a ball, a jet ahead, and a jet a port
/// (degrees round the bore from straight up, metres long).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Device {
    pub ball_m: f32,
    pub forward_m: f32,
    pub jets: Vec<(f32, f32)>,
    pub jet_wide: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuppressedFlash {
    pub rest_s: f32,
    pub ball_m: f32,
    pub brightness: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlashTuning {
    pub life_s: f32,
    pub colour: Rgb,
    pub brightness: f32,
    pub vary: f32,
    pub bare: Device,
    pub devices: HashMap<String, Device>,
    pub suppressed: SuppressedFlash,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightTuning {
    pub lumens: f32,
    pub colour: Rgb,
    pub range_m: f32,
    pub life_s: f32,
    pub ahead_m: f32,
    pub vary: f32,
    pub suppressed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wisp {
    pub alpha: f32,
    pub life_s: (f32, f32),
    pub size_m: (f32, f32),
    pub speed_ms: (f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuppressedSmoke {
    pub muzzle: f32,
    pub port: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SmokeTuning {
    pub colour: Rgb,
    pub muzzle: Wisp,
    pub port: Wisp,
    pub drag: f32,
    pub rise_ms: f32,
    pub wind: f32,
    pub build: f32,
    pub build_most: f32,
    pub gap_s: f32,
    pub suppressed: SuppressedSmoke,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SparkTuning {
    pub steel: u32,
    pub ricochet: u32,
    pub colour: Rgb,
    pub brightness: f32,
    pub life_s: (f32, f32),
    pub speed_ms: (f32, f32),
    pub size_m: f32,
    pub long: f32,
    pub spread_deg: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Puff {
    pub colour: Rgb,
    pub alpha: f32,
    pub size_m: (f32, f32),
    pub life_s: f32,
    pub speed_ms: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum BitKind {
    Clod,
    Splinter,
    Chip,
    Shard,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bits {
    pub kind: BitKind,
    pub count: u32,
    pub colour: Rgb,
    pub size_m: (f32, f32),
    pub speed_ms: (f32, f32),
    pub life_s: f32,
}

/// What one kind of surface throws and keeps.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Surface {
    pub puff: Option<Puff>,
    pub bits: Option<Bits>,
    pub sparks: bool,
    /// The hole: metres across, least and most.
    pub mark: Option<(f32, f32)>,
}

/// What water throws where a bullet goes in: one sheet of spray,
/// standing on the water.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Splash {
    pub colour: Rgb,
    pub alpha: f32,
    /// Metres across and high, at first and at the end.
    pub size_m: (f32, f32),
    pub life_s: f32,
}

/// How many times as bright a sheet from a file is drawn as it is, to
/// make up for what the stand-in was that every other value here was
/// set against. A stand-in is drawn as it is.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gains {
    pub glow: f32,
    pub dust: f32,
    pub mark: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImpactTuning {
    pub full_energy_j: f32,
    pub least: f32,
    pub sparks: SparkTuning,
    pub surfaces: HashMap<Material, Surface>,
    pub water: Splash,
    pub mark_lift_m: f32,
}

/// `weapon_effects.ron`.
#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectsTuning {
    pub limits: Limits,
    pub sheets: Gains,
    pub flash: FlashTuning,
    pub light: LightTuning,
    pub smoke: SmokeTuning,
    pub impacts: ImpactTuning,
}

impl EffectsTuning {
    pub fn load() -> Self {
        let path = on_disk(EFFECTS_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        assert!(
            tuning.flash.life_s > 0.0 && tuning.light.life_s > 0.0 && tuning.smoke.gap_s > 0.0,
            "{EFFECTS_FILE}: every time is above zero"
        );
        let gains = tuning.sheets;
        assert!(
            gains.glow > 0.0 && gains.dust > 0.0 && gains.mark > 0.0,
            "{EFFECTS_FILE}: every gain is above zero"
        );
        // A mesh of quads is indexed by sixteen bits.
        assert!(
            tuning
                .limits
                .glow
                .max(tuning.limits.dust)
                .max(tuning.limits.marks)
                <= 16_000,
            "{EFFECTS_FILE}: a limit is at most 16000"
        );
        tuning
    }

    /// Every muzzle device it names is an item.
    pub fn check(&self, defs: &Definitions) {
        for id in self.flash.devices.keys() {
            assert!(
                defs.find(id).is_some(),
                "{EFFECTS_FILE}: no item `{id}` for a muzzle device"
            );
        }
    }
}

#[cfg(test)]
impl EffectsTuning {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(
            include_str!("../../../assets/data/weapon_effects.ron"),
            EFFECTS_FILE,
        )
    }
}

/// What a weapon last did, for what depends on the shots before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fired {
    /// When it last fired, seconds of the game's clock.
    pub at: f32,
    /// How many shots the burst it is in has had.
    pub run: u32,
    pub suppressed: bool,
}

/// The live quads of both sheets and what makes them vary.
#[derive(Resource, Debug)]
pub struct Effects {
    pub glow: Pool,
    pub dust: Pool,
    pub dice: Dice,
    pub fired: HashMap<ItemId, Fired>,
}

impl Effects {
    pub fn new(limits: &Limits) -> Self {
        Self {
            glow: Pool::new(limits.glow),
            dust: Pool::new(limits.dust),
            dice: Dice::new(0x57_35),
            fired: HashMap::new(),
        }
    }
}

/// How much there is, for the Weapon tab.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub glow: usize,
    pub dust: usize,
    pub lights: usize,
    pub marks: usize,
}

/// The effects are made here, in `Update`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EffectSystems;

fn check_data(tuning: Res<EffectsTuning>, defs: Res<Definitions>) {
    tuning.check(&defs);
}

/// Moves the quads on by the frame, in the wind there is.
fn step(
    time: Res<Time>,
    wind: Option<Res<crate::world::wind::Wind>>,
    mut effects: ResMut<Effects>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 || (effects.glow.live().is_empty() && effects.dust.live().is_empty()) {
        return;
    }
    let wind = wind.map_or(Vec3::ZERO, |wind| {
        let over = wind.velocity();
        Vec3::new(over.x, 0.0, over.y)
    });
    effects.glow.step(dt, wind);
    effects.dust.step(dt, wind);
}

pub(super) fn build(app: &mut App) {
    let tuning = EffectsTuning::load();
    app.insert_resource(Effects::new(&tuning.limits))
        .insert_resource(impact::Marks::new(tuning.limits.marks))
        .insert_resource(tuning)
        .init_resource::<Counts>()
        .add_systems(Startup, (check_data, draw::setup, muzzle::setup))
        .add_systems(
            Update,
            (
                step,
                muzzle::dim,
                muzzle::shots,
                impact::strikes,
                heat::smoke,
                heat::glow,
            )
                .chain()
                .in_set(EffectSystems),
        )
        .add_systems(
            PostUpdate,
            draw::draw.after(bevy::transform::TransformSystems::Propagate),
        );
}

/// Whether the systems here can be run at all.
#[cfg(test)]
pub fn check_systems(world: &mut World) {
    use bevy::ecs::system::IntoSystem;
    IntoSystem::into_system(step).initialize(world);
    IntoSystem::into_system(muzzle::dim).initialize(world);
    IntoSystem::into_system(muzzle::shots).initialize(world);
    IntoSystem::into_system(impact::strikes).initialize(world);
    IntoSystem::into_system(heat::smoke).initialize(world);
    IntoSystem::into_system(heat::glow).initialize(world);
    IntoSystem::into_system(draw::draw).initialize(world);
    IntoSystem::into_system(draw::setup).initialize(world);
    IntoSystem::into_system(muzzle::setup).initialize(world);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file reads, names real items, has every surface but flesh,
    /// and the handoff's figures.
    #[test]
    fn the_data_is_whole() {
        let tuning = EffectsTuning::from_repository();
        let defs = Definitions::from_repository();
        tuning.check(&defs);
        for material in Material::ALL {
            assert_eq!(
                tuning.impacts.surfaces.contains_key(&material),
                material != Material::Flesh,
                "{material:?}"
            );
        }
        assert_eq!(
            tuning.limits,
            Limits {
                glow: 256,
                dust: 512,
                lights: 4,
                marks: 128
            }
        );
        assert!(tuning.flash.life_s <= 0.025 && tuning.light.life_s <= 0.025);
        assert_eq!(tuning.flash.bare.ball_m, 0.20);
        assert_eq!(
            tuning.flash.devices["MOD_MUZZLE_PWS_FRC_TRIAD"].jets.len(),
            3
        );
        assert_eq!(tuning.flash.suppressed.rest_s, 30.0);
        let smoke = tuning.smoke.muzzle.life_s;
        assert!(smoke.0 >= 2.0 && smoke.1 <= 3.0);
    }

    /// What it costs with both pools at their limits: a shot, thirty
    /// strikes, and a frame's step and meshes. Printed for the report;
    /// the whole of it is well under a millisecond a frame.
    #[test]
    fn the_effects_cost_little() {
        use super::{
            draw::{Buffers, Eye, fill, fill_marks},
            impact::{Hit, Marks, mark_of, strike},
            muzzle::{Flash, Muzzle, built_up, device, flash, wisp},
        };
        use std::time::Instant;
        let tuning = EffectsTuning::from_repository();
        let mut effects = Effects::new(&tuning.limits);
        let mut marks = Marks::new(tuning.limits.marks);
        let ports = device(&tuning.flash, ["MOD_MUZZLE_PWS_FRC_TRIAD"]);
        let muzzle = Muzzle {
            at: Vec3::new(0.0, 1.5, -0.6),
            way: Vec3::NEG_Z,
            up: Vec3::Y,
            anchor: None,
        };
        let surface = &tuning.impacts.surfaces[&Material::Concrete];
        let steel = &tuning.impacts.surfaces[&Material::ThickSteel];
        let eye = Eye {
            at: Vec3::new(0.0, 1.6, 0.0),
            right: Vec3::X,
            up: Vec3::Y,
        };
        let mut out = Buffers::default();
        let (mut shot_s, mut strikes_s, mut frame_s) = (0.0, 0.0, 0.0);
        let frames = 300;
        for frame in 0..frames {
            let effects = &mut effects;
            let from = Instant::now();
            effects.glow.step(1.0 / 60.0, Vec3::X);
            effects.dust.step(1.0 / 60.0, Vec3::X);
            let live = fill(&effects.glow, &eye, |_| None, false, &mut out)
                + fill(&effects.dust, &eye, |_| None, true, &mut out);
            fill_marks(marks.live(), marks.most(), 0.003, &mut out);
            frame_s += from.elapsed().as_secs_f64();
            if frame > 60 {
                assert_eq!(
                    live,
                    tuning.limits.glow + tuning.limits.dust,
                    "at the limits"
                );
            }

            let from = Instant::now();
            flash(
                &tuning.flash,
                ports,
                &muzzle,
                Flash::Open,
                &mut effects.dice,
                &mut effects.glow,
            );
            wisp(
                &tuning.smoke,
                &tuning.smoke.muzzle,
                (muzzle.at, muzzle.way),
                built_up(&tuning.smoke, frame),
                &mut effects.dice,
                &mut effects.dust,
            );
            shot_s += from.elapsed().as_secs_f64();

            let from = Instant::now();
            for index in 0..30 {
                let hit = Hit {
                    point: Vec3::new(index as f32 * 0.1, 0.5, -30.0),
                    normal: Vec3::Z,
                    way: Vec3::NEG_Z,
                    energy: 1400.0,
                    ricochet: index % 5 == 0,
                };
                let of = if index % 2 == 0 { surface } else { steel };
                strike(
                    &tuning.impacts,
                    of,
                    &hit,
                    &mut effects.dice,
                    (&mut effects.glow, &mut effects.dust),
                );
                if let Some(mark) = mark_of(Material::Concrete, of, &hit, &mut effects.dice) {
                    marks.add(mark);
                }
            }
            strikes_s += from.elapsed().as_secs_f64();
        }
        assert_eq!(marks.live().len(), tuning.limits.marks);
        let each = |sum: f64| sum / f64::from(frames) * 1e3;
        println!(
            "effects, pools at their limits ({} glow, {} dust, {} marks): a shot {:.4} ms, \
             thirty strikes {:.4} ms, a frame's step and meshes {:.4} ms",
            tuning.limits.glow,
            tuning.limits.dust,
            tuning.limits.marks,
            each(shot_s),
            each(strikes_s),
            each(frame_s)
        );
        assert!(each(shot_s) + each(strikes_s) + each(frame_s) < 1.0);
    }
}
