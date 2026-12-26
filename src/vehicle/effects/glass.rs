/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Rain on the glass (handoff V10, step 5). Each pane of a vehicle has a
//! small map of how wet each part of it is: rain fills it, a wiper's
//! blade empties the cells it sweeps over, and it fills again behind
//! the blade. The drops are drawn from the map: a cell shows as many as
//! it is wet, in places that change each time it is wiped, and a film
//! over the wet cells dulls what is seen through them. On the swept
//! pane they are drawn out upward with road speed; on the others they
//! run down.
//!
//! The drops are quads that stand just off the glass, on the vehicle's
//! own sheet: they are not in the glass's material, which would need a
//! shader that cannot be tried without the game running (see the
//! record). Only the vehicle the eye is in or nearest to has them.

use bevy::prelude::*;

use super::{
    EffectsState, Forced, GlassQuad, Kind, Seen, Sky, Switches, VehicleEffects, block,
    sheet::dust::DROP,
};
use crate::{
    effects::{rgb, sheet::dust::PUFF},
    vehicle::definition::{
        Definitions, VehicleDef,
        effects::{GlassDef, Pane},
    },
    weather::precipitation::intensity::TRACE_RATE,
};

/// Cells across and up a pane.
pub const COLS: usize = 24;
pub const ROWS: usize = 10;

/// How wet each part of one pane is, 0 to 1, and how many times each
/// has been wiped.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub wet: Vec<f32>,
    pub wiped: Vec<u16>,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            wet: vec![0.0; COLS * ROWS],
            wiped: vec![0; COLS * ROWS],
        }
    }
}

impl Grid {
    /// The middle of a cell on its pane: metres right and up of the
    /// pane's middle.
    pub fn middle(pane: &Pane, col: usize, row: usize) -> Vec2 {
        Vec2::new(
            ((col as f32 + 0.5) / COLS as f32 * 2.0 - 1.0) * pane.half.0,
            ((row as f32 + 0.5) / ROWS as f32 * 2.0 - 1.0) * pane.half.1,
        )
    }

    /// How wet the pane is at a place on it.
    #[cfg(test)]
    pub fn at(&self, pane: &Pane, place: Vec2) -> f32 {
        let col = ((place.x / pane.half.0 + 1.0) * 0.5 * COLS as f32) as usize;
        let row = ((place.y / pane.half.1 + 1.0) * 0.5 * ROWS as f32) as usize;
        self.wet[row.min(ROWS - 1) * COLS + col.min(COLS - 1)]
    }

    /// How wet it is all over, 0 to 1.
    pub fn mean(&self) -> f32 {
        self.wet.iter().sum::<f32>() / self.wet.len() as f32
    }
}

/// A vehicle's panes, and where each wiper arm was last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coverage {
    pub panes: Vec<Grid>,
    pub arms: Vec<f32>,
}

/// Rain of `rate` mm/h falls on a pane for `dt` seconds, or it dries.
pub fn rain_on(def: &GlassDef, pane: &Pane, grid: &mut Grid, rate: f32, dt: f32) {
    let change = if rate > TRACE_RATE {
        (rate / def.full_rate).min(1.5) * pane.catches * dt / def.fill_s
    } else {
        -dt / def.dry_s
    };
    for wet in &mut grid.wet {
        *wet = (*wet + change).clamp(0.0, 1.0);
    }
}

/// A blade whose arm turns about `pivot` (on the pane) goes from one
/// angle to another, degrees round from the pane's right toward its up:
/// the cells it passes over are dry, and wiped once more.
pub fn wipe(def: &GlassDef, pane: &Pane, grid: &mut Grid, pivot: Vec2, (from, to): (f32, f32)) {
    let sweep = to - from;
    let cell = Vec2::new(pane.half.0 / COLS as f32, pane.half.1 / ROWS as f32);
    // A cell whose middle the blade's edge comes within is taken.
    let reach = cell.length();
    for row in 0..ROWS {
        for col in 0..COLS {
            let off = Grid::middle(pane, col, row) - pivot;
            let far = off.length();
            if far < def.blade_m.0 - reach || far > def.blade_m.1 + reach {
                continue;
            }
            let round = off.y.atan2(off.x).to_degrees();
            let margin = (reach / far.max(1e-3)).to_degrees();
            let mut ahead = (round - from).rem_euclid(360.0);
            if ahead > 180.0 {
                ahead -= 360.0;
            }
            let inside = if sweep >= 0.0 {
                ahead >= -margin && ahead <= sweep + margin
            } else {
                ahead <= margin && ahead >= sweep - margin
            };
            if inside {
                let index = row * COLS + col;
                if grid.wet[index] > 0.0 {
                    grid.wiped[index] = grid.wiped[index].wrapping_add(1);
                }
                grid.wet[index] = 0.0;
            }
        }
    }
}

fn hash(a: u32, b: u32, c: u32) -> f32 {
    let mut h = a
        .wrapping_mul(0x85EB_CA6B)
        .wrapping_add(b.wrapping_mul(0xC2B2_AE35))
        .wrapping_add(c.wrapping_mul(0x27D4_EB2F));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// How many drops a cell that wet shows.
pub fn drops_in(def: &GlassDef, pane: &Pane, wet: f32) -> u32 {
    let area = (pane.half.0 * 2.0 / COLS as f32) * (pane.half.1 * 2.0 / ROWS as f32);
    (wet.clamp(0.0, 1.0) * def.drops_m2 * area).round() as u32
}

/// The quads of one pane: the film of its wet cells and its drops, in
/// the vehicle's frame. No more than `room` of them.
pub fn quads(
    def: &GlassDef,
    (pane, number): (&Pane, usize),
    grid: &Grid,
    vehicle: Entity,
    speed: f32,
    room: usize,
    out: &mut Vec<GlassQuad>,
) {
    let (right, up, face) = (pane.right(), pane.up(), pane.out());
    let cell = Vec2::new(
        pane.half.0 * 2.0 / COLS as f32,
        pane.half.1 * 2.0 / ROWS as f32,
    );
    let colour = rgb(def.colour);
    // Drawn out upward by the air on the swept pane; running down the
    // others.
    let (long, shift) = if pane.wiped {
        let long = 1.0 + (def.streak * (speed - def.streak_from_ms).max(0.0)).min(def.streak_most);
        (long, 1.0)
    } else {
        (1.6, -1.0)
    };
    let full = out.len() + room;
    for row in 0..ROWS {
        for col in 0..COLS {
            let index = row * COLS + col;
            let wet = grid.wet[index];
            if wet <= 0.02 || out.len() >= full {
                continue;
            }
            let middle = Grid::middle(pane, col, row);
            let base = pane.at() + face * def.lift_m;
            if def.film_alpha > 0.0 {
                out.push(GlassQuad {
                    vehicle,
                    at: base + right * middle.x + up * middle.y,
                    right: right * cell.x * 0.9,
                    up: up * cell.y * 0.9,
                    out: face,
                    cell: PUFF.first + (index % usize::from(PUFF.count)) as u8,
                    colour: [colour.x, colour.y, colour.z, def.film_alpha * wet],
                });
            }
            let seed = (number as u32) << 20 | (index as u32) << 4;
            let wiped = u32::from(grid.wiped[index]);
            for drop in 0..drops_in(def, pane, wet) {
                if out.len() >= full {
                    break;
                }
                let at = middle
                    + Vec2::new(
                        (hash(seed, drop, wiped) - 0.5) * cell.x,
                        (hash(seed + 1, drop, wiped) - 0.5) * cell.y,
                    );
                let size = def.drop_m.0
                    + (def.drop_m.1 - def.drop_m.0) * hash(seed + 2, drop, wiped).powi(2);
                let tall = size * long;
                out.push(GlassQuad {
                    vehicle,
                    at: base + right * at.x + up * (at.y + shift * (tall - size) * 0.5),
                    right: right * size * 0.5,
                    up: up * tall * 0.5,
                    out: face,
                    cell: DROP.first
                        + (hash(seed + 3, drop, wiped) * f32::from(DROP.count)) as u8 % DROP.count,
                    colour: [colour.x, colour.y, colour.z, def.alpha],
                });
            }
        }
    }
}

/// A wiper arm on the pane it sweeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    /// Which of the definition's arms it is.
    pub index: usize,
    /// Where it turns, on the pane: metres right and up of its middle.
    pub pivot: Vec2,
    /// The way its blade lies with the arm at 0 degrees.
    pub rest: f32,
    /// The arm's angle parked and at the far end of its sweep.
    pub sweep: (f32, f32),
}

impl Arm {
    /// The way the blade lies with the arm this far across its sweep,
    /// 0 to 1: degrees round from the pane's right toward its up.
    pub fn lies(&self, across: f32) -> f32 {
        self.rest + self.sweep.0 + (self.sweep.1 - self.sweep.0) * across
    }
}

/// The wiper arms that sweep pane `number`, by the arms of the
/// definition's wipers. Of several swept panes (a windshield in two
/// pieces) an arm sweeps the one its spindle is at.
pub fn arms(def: &VehicleDef, glass: &GlassDef, number: usize) -> Vec<Arm> {
    let (Some(chassis), Some(pane)) = (&def.chassis, glass.panes.get(number)) else {
        return Vec::new();
    };
    // How far a point is from a pane: beyond its edges and off its
    // plane.
    let away = |pane: &Pane, at: Vec3| {
        let off = at - pane.at();
        let beyond = Vec2::new(
            off.dot(pane.right()).abs() - pane.half.0,
            off.dot(pane.up()).abs() - pane.half.1,
        )
        .max(Vec2::ZERO);
        beyond.length() + off.dot(pane.out()).abs()
    };
    chassis
        .controls
        .wipers
        .arms
        .iter()
        .zip(&glass.blades_deg)
        .enumerate()
        .filter_map(|(index, ((name, parked, far), rest))| {
            let node = def.model.index(name)?;
            let at = def.model.to_root(node, |_, rest| *rest).translation;
            let (nearest, _) = glass
                .panes
                .iter()
                .enumerate()
                .filter(|(_, pane)| pane.wiped)
                .min_by(|a, b| away(a.1, at).total_cmp(&away(b.1, at)))?;
            let off = at - pane.at();
            (nearest == number).then(|| Arm {
                index,
                pivot: Vec2::new(off.dot(pane.right()), off.dot(pane.up())),
                rest: *rest,
                sweep: (*parked, *far),
            })
        })
        .collect()
}

pub(super) fn run(
    time: Res<Time>,
    defs: Res<Definitions>,
    (switches, forced): (Res<Switches>, Res<Forced>),
    sky: Sky,
    mut effects: ResMut<VehicleEffects>,
    mut vehicles: Query<(Seen, &mut EffectsState)>,
) {
    let dt = time.delta_secs();
    let effects = &mut *effects;
    effects.glass.clear();
    let room = effects.limits().drops;
    for ((entity, vehicle, placed, _, gear, _, _, cab, panels, ..), mut state) in &mut vehicles {
        let Some((def, block)) = block(&defs, vehicle) else {
            continue;
        };
        let glass = &block.glass;
        if !state.nearest || state.distance > glass.near_m {
            continue;
        }
        let rate = forced
            .rain
            .unwrap_or_else(|| sky.air(placed.translation().y).rain);
        let Coverage { panes, arms: last } = &mut state.glass;
        panes.resize(glass.panes.len(), Grid::default());
        let mut wettest = 0.0_f32;
        for (number, (pane, grid)) in glass.panes.iter().zip(panes).enumerate() {
            let shut = pane
                .panel
                .as_ref()
                .and_then(|panel| def.panel(panel))
                .zip(panels)
                .is_none_or(|(panel, panels)| panels.fraction(panel) < 0.05);
            if !shut {
                continue;
            }
            rain_on(glass, pane, grid, rate, dt);
            if pane.wiped
                && let Some(cab) = cab
            {
                // Each arm's last angle is kept by the arm, whichever
                // pane it is on.
                for arm in arms(def, glass, number) {
                    if last.len() <= arm.index {
                        last.resize(arm.index + 1, f32::NAN);
                    }
                    let last = &mut last[arm.index];
                    let now = arm.lies(cab.wiper_sweep);
                    let was = if last.is_nan() { now } else { *last };
                    *last = now;
                    if was != now {
                        wipe(glass, pane, grid, arm.pivot, (was, now));
                    }
                }
            }
            wettest = wettest.max(grid.mean());
            if switches.on(Kind::Drops) {
                let left = room.saturating_sub(effects.glass.len());
                quads(
                    glass,
                    (pane, number),
                    grid,
                    entity,
                    gear.speed.abs(),
                    left,
                    &mut effects.glass,
                );
            }
        }
        let slot = &mut effects.asked.strength[Kind::Drops.index()];
        *slot = slot.max(wettest);
        effects.asked.quads[Kind::Drops.index()] += effects.glass.len() as u32;
    }
}
