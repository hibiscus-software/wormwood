/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The glow of the lamps and their beams in thick air (handoff V10,
//! step 4).
//!
//! A lit lamp is a soft glow on its lens that is seen far beyond the
//! reach of its light: from far off it is never smaller than a point of
//! light, it fades with the angle to the way the lens faces (none from
//! behind), the air between dims it, and a broken lamp has none.
//!
//! A lit headlamp shows a faint cone where the air has something in it:
//! fog, rain, dust or spray near the lamp. In clear dry air there is
//! none. It is a cone of added light that fades toward its end and at
//! its edges; the renderer has no volumetric light for it.

use bevy::prelude::*;

use super::{
    Air, Cone, EffectsState, Flare, Forced, Kind, Scene, Seen, Sky, Switches, VehicleEffects,
    block, smooth,
};
use crate::{
    effects::rgb,
    vehicle::definition::{
        Definitions,
        effects::{BeamDef, EffectsDef, Glow, GlowDef, LampKind, xyz},
    },
};

/// What a vehicle's lamps are doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lit {
    /// 0 out, 1 dipped, 2 main beam.
    pub head: u8,
    /// 0 out, 1 lit, 2 braking.
    pub tail: u8,
    /// The indicators that are lit now: left, right.
    pub turn: (bool, bool),
    /// How bright the battery makes them, 0 to 1.
    pub share: f32,
    /// Each headlamp is whole: left, right.
    pub whole: [bool; 2],
    /// The reversing lamps, the fog lamps and the spot lamps are lit.
    pub reverse: bool,
    pub fog: bool,
    pub spot: bool,
}

impl Default for Lit {
    fn default() -> Self {
        Self {
            head: 0,
            tail: 0,
            turn: (false, false),
            share: 1.0,
            whole: [true; 2],
            reverse: false,
            fog: false,
            spot: false,
        }
    }
}

impl Lit {
    /// Nothing is lit.
    pub fn dark(&self) -> bool {
        self.head == 0
            && self.tail == 0
            && !self.turn.0
            && !self.turn.1
            && !self.reverse
            && !self.fog
            && !self.spot
    }
}

/// The glow a lamp of this kind has now, if it is lit.
pub fn glow_of<'a>(def: &'a GlowDef, kind: LampKind, lit: &Lit) -> Option<&'a Glow> {
    match kind {
        LampKind::Head(side) if !lit.whole.get(side).copied().unwrap_or(true) => None,
        LampKind::Head(_) => match lit.head {
            0 => None,
            1 => Some(&def.dipped),
            _ => Some(&def.main),
        },
        LampKind::Tail => match lit.tail {
            0 => None,
            1 => Some(&def.tail),
            _ => Some(&def.brake),
        },
        LampKind::TurnLeft => lit.turn.0.then_some(&def.turn),
        LampKind::TurnRight => lit.turn.1.then_some(&def.turn),
        // With the lights, whatever the brake does.
        LampKind::Marker => (lit.head > 0).then_some(&def.tail),
        LampKind::Brake => (lit.tail == 2).then_some(&def.brake),
        LampKind::Reverse => def.reverse.as_ref().filter(|_| lit.reverse),
        LampKind::Fog => def.fog.as_ref().filter(|_| lit.fog),
        LampKind::Spot => def.spot.as_ref().filter(|_| lit.spot),
    }
}

/// Which cone of the data a lamp throws now, if it throws one, and
/// whether it is the main beam's: a headlamp's, a fog lamp's.
pub fn beam_of(def: &BeamDef, kind: LampKind, lit: &Lit) -> Option<((f32, f32, f32), bool)> {
    match kind {
        LampKind::Head(_) if lit.head >= 2 => Some((def.main, true)),
        LampKind::Head(_) => Some((def.dipped, false)),
        LampKind::Fog => def.fog_lamp.map(|cone| (cone, false)),
        _ => None,
    }
}

/// The glow of a lens at `at` that faces `facing`, seen from `eye`
/// through air that takes `extinction` out of light a metre.
pub fn flare(
    def: &GlowDef,
    glow: &Glow,
    share: f32,
    (at, facing): (Vec3, Vec3),
    eye: Vec3,
    air: &Air,
) -> Option<Flare> {
    let to_eye = eye - at;
    let distance = to_eye.length();
    if distance > def.far_m || distance < 1e-3 {
        return None;
    }
    let off = facing.angle_between(to_eye).to_degrees();
    let seen = 1.0 - smooth(def.full_deg, def.none_deg, off);
    let through = (-air.extinction.max(0.0) * distance).exp();
    let lit = def.day + (1.0 - def.day) * air.night.clamp(0.0, 1.0);
    // From far off it is held at the size of a point of light, and is
    // then dimmer than it would be close by.
    let size = glow.size_m.max(distance * def.least_mrad / 1000.0);
    let held = (glow.size_m / size).sqrt();
    let bright = glow.brightness * share.clamp(0.0, 1.0) * seen * through * held * lit;
    (bright > 1e-4).then(|| Flare {
        // Toward the eye, off the lens.
        at: at + to_eye / distance * 0.03,
        size,
        colour: rgb(glow.colour) * bright,
    })
}

/// How much the air shows of a beam, 0 (clear and dry) to 1: `dust` is
/// how many quads of dust and spray hang near the lamp.
pub fn thickness(def: &BeamDef, air: &Air, dust: f32) -> f32 {
    let fog = smooth(def.fog.0, def.fog.1, air.extinction) * def.fog_share;
    let rain = smooth(def.rain.0, def.rain.1, air.rain) * def.rain_share;
    let dust = smooth(def.dust.0, def.dust.1, dust) * def.dust_share;
    (fog + rain + dust).clamp(0.0, 1.0)
}

/// The cone of a headlamp at `at` that faces `facing` (`up` is the
/// vehicle's), dipped or on main beam, in air of that `thickness`.
#[cfg(test)]
pub fn cone(
    def: &BeamDef,
    main: bool,
    air: (f32, f32, f32),
    lamp: (Vec3, Vec3, Vec3),
) -> Option<Cone> {
    cone_of(
        def,
        (if main { def.main } else { def.dipped }, main),
        air,
        lamp,
    )
}

/// The cone of a lamp whose beam is `long` metres, `half` degrees wide
/// each way and `dip` degrees below the level.
pub fn cone_of(
    def: &BeamDef,
    ((long, half, dip), main): ((f32, f32, f32), bool),
    (thickness, share, night): (f32, f32, f32),
    (at, facing, up): (Vec3, Vec3, Vec3),
) -> Option<Cone> {
    let lit = def.day + (1.0 - def.day) * night.clamp(0.0, 1.0);
    let bright = def.brightness
        * thickness
        * share.clamp(0.0, 1.0)
        * lit
        * if main { def.main_more } else { 1.0 };
    (bright > 1e-4).then(|| Cone {
        from: at,
        way: (facing - up * dip.to_radians().tan()).normalize_or(facing),
        long,
        spread: half.to_radians().tan(),
        colour: rgb(def.colour) * bright,
    })
}

pub(super) fn run(
    defs: Res<Definitions>,
    (scene, switches, forced): (Res<Scene>, Res<Switches>, Res<Forced>),
    sky: Sky,
    mut effects: ResMut<VehicleEffects>,
    vehicles: Query<(Seen, &EffectsState)>,
) {
    let effects = &mut *effects;
    effects.flares.clear();
    effects.cones.clear();
    let limits = *effects.limits();
    for ((_, vehicle, placed, _, _, _, _, cab, _, parts, _), state) in &vehicles {
        let (Some((def, block)), Some(cab)) = (block(&defs, vehicle), cab) else {
            continue;
        };
        let lit = Lit {
            head: cab.head,
            tail: cab.tail,
            turn: cab.turn_lit,
            share: cab.lamp_share,
            whole: parts.map_or([true; 2], |parts| parts.lamps),
            reverse: cab.reverse,
            fog: cab.fog || forced.fog,
            spot: cab.spot || forced.spot,
        };
        if lit.dark() {
            continue;
        }
        let affine = placed.affine();
        let air = sky.air(placed.translation().y);
        let beams = state.within && state.distance <= block.beam.far_m && switches.on(Kind::Beam);
        for lamp in &block.lamps {
            let Some(glow) = glow_of(&block.glow, lamp.kind, &lit) else {
                continue;
            };
            let at = affine.transform_point3(EffectsDef::point(def, &lamp.at));
            let facing = affine
                .transform_vector3(xyz(lamp.facing))
                .normalize_or(Vec3::NEG_Z);
            // In its own colour, if it has one.
            let own = lamp.colour.map(|colour| Glow { colour, ..*glow });
            let glow = own.as_ref().unwrap_or(glow);
            if switches.on(Kind::LensGlow)
                && effects.flares.len() < limits.lamps
                && let Some(flare) =
                    flare(&block.glow, glow, lit.share, (at, facing), scene.eye, &air)
            {
                effects.asked.quads[Kind::LensGlow.index()] += 1;
                effects.asked.strength[Kind::LensGlow.index()] = 1.0;
                effects.flares.push(flare);
            }
            if !beams || effects.cones.len() >= limits.beams {
                continue;
            }
            let Some((shape, main)) = beam_of(&block.beam, lamp.kind, &lit) else {
                continue;
            };
            let long = shape.0;
            // What hangs in the air where the beam goes.
            let middle = at + facing * long * 0.5;
            let near = effects
                .dust
                .live()
                .iter()
                .filter(|particle| {
                    Kind::ALL
                        .get(usize::from(particle.tag).wrapping_sub(1))
                        .is_some_and(|kind| kind.hangs())
                        && particle.at.distance_squared(middle) < long * long * 0.25
                })
                .count();
            let thick = thickness(&block.beam, &air, near as f32);
            let slot = &mut effects.asked.strength[Kind::Beam.index()];
            *slot = slot.max(thick);
            if let Some(cone) = cone_of(
                &block.beam,
                (shape, main),
                (thick, lit.share, air.night),
                (at, facing, *placed.up()),
            ) {
                effects.asked.quads[Kind::Beam.index()] += 1;
                effects.cones.push(cone);
            }
        }
    }
}
