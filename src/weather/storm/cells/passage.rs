/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a storm cell does at a place on the ground as it passes over.
//!
//! Seen from a point in the cell's path, in order:
//!
//! 1. **The anvil** slides overhead, kilometres ahead of the rain: the
//!    sky closes and the light falls ([`Passage::cover`],
//!    [`Passage::gloom`]). The wind eases as the air is drawn towards the
//!    updraught ([`Passage::lull`]).
//! 2. **The gust front**, the edge of the cold air spreading out under
//!    the downdraught, some minutes ahead of the rain: the wind swings
//!    round to blow out of the storm and rises within seconds
//!    ([`Passage::outflow`]), and the temperature falls behind it
//!    ([`Passage::cooling`]).
//! 3. **The core**: heavy rain ([`Passage::rain`]) under the darkest
//!    cloud.
//! 4. **Clearing**: the rain thins, the cold pool and the anvil pass on.
//!
//! All of it is a smooth function of the place and the cell, so nothing
//! steps as the cell moves; the gust front is the sharpest edge
//! ([`FRONT_WIDTH`]).

use bevy::math::Vec2;

use super::{StormCell, lifecycle::smoothstep};

/// The rain core reaches from the cell's middle to this share of its
/// radius at full rate, and thins to nothing by the second.
const RAIN_CORE: (f32, f32) = (0.45, 1.15);
/// The rain falls a little behind the updraught, in radii.
const RAIN_LAG: f32 = 0.15;
/// The gust front's distance from the cell's middle, in radii: when the
/// outflow starts, and how much further it has spread at its furthest,
/// ahead of the cell and behind it.
const FRONT_START: f32 = 1.2;
const FRONT_SPREAD_AHEAD: f32 = 1.0;
const FRONT_SPREAD_BEHIND: f32 = 0.25;
/// Width of the gust front, metres: the wind rises across it (some
/// twenty seconds at a cell's speed).
pub const FRONT_WIDTH: f32 = 220.0;
/// The outflow is strongest just behind its front and weaker towards the
/// middle of the cell, where the air is still coming down: this share of
/// the peak at the middle.
const OUTFLOW_MIDDLE: f32 = 0.3;
/// The temperature falls over this distance behind the front, metres.
const COOLING_WIDTH: f32 = 1_500.0;
/// The air is drawn in over this distance ahead of the front, metres,
/// and the wind there falls by this share at most.
const INFLOW_REACH: f32 = 6_000.0;
const INFLOW_LULL: f32 = 0.55;
/// The dark base reaches this far in radii: fully closed to the first,
/// open by the second.
const BASE_EDGE: (f32, f32) = (0.8, 1.35);
/// The anvil closes the sky to this share of its reach and has thinned
/// to nothing at its rim.
const ANVIL_EDGE: f32 = 0.7;
/// What is left of the light under cloud that already closes the sky,
/// under the anvil and under the core's base. Global illuminance under a
/// cumulonimbus is a twentieth of the clear sky's or less; an overcast
/// passes a quarter (Kasten and Czeplak), so the core takes it down by
/// another five.
const ANVIL_GLOOM: f32 = 0.6;
const CORE_GLOOM: f32 = 0.3;

/// What the storm cells do at a place on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passage {
    /// Rain rate, mm/h.
    pub rain: f32,
    /// The outflow wind, m/s, world XZ.
    pub outflow: Vec2,
    /// How strong the outflow is against its cell's peak, 0 to 1 (squall
    /// gusts).
    pub squall: f32,
    /// Share of the wind lost to the inflow ahead of the storm, 0 to
    /// [`INFLOW_LULL`].
    pub lull: f32,
    /// Change of the air temperature, °C (zero or negative).
    pub cooling: f32,
    /// How much of the sky overhead the storm's cloud closes, 0 to 1.
    pub cover: f32,
    /// Factor on the light under a closed sky, 1 (none) down to
    /// [`ANVIL_GLOOM`] × [`CORE_GLOOM`].
    pub gloom: f32,
}

impl Default for Passage {
    fn default() -> Self {
        Self {
            rain: 0.0,
            outflow: Vec2::ZERO,
            squall: 0.0,
            lull: 0.0,
            cooling: 0.0,
            cover: 0.0,
            gloom: 1.0,
        }
    }
}

impl StormCell {
    /// The middle of the cell's rain: a little behind the updraught.
    pub fn rain_center(&self) -> Vec2 {
        self.position - self.heading() * (RAIN_LAG * self.radius)
    }
}

impl Passage {
    /// One cell's passage at `at` (world XZ).
    pub fn of(cell: &StormCell, at: Vec2) -> Self {
        let rel = at - cell.position;
        let heading = cell.heading();
        let distance = rel.length();
        let outward = rel.try_normalize().unwrap_or(heading);
        let radius = cell.radius;

        let rain_distance = at.distance(cell.rain_center());
        let rain = cell.core_rate()
            * cell.activity()
            * (1.0 - smoothstep(RAIN_CORE.0 * radius, RAIN_CORE.1 * radius, rain_distance));

        // The front is further out ahead of the cell than behind it.
        let front = cell.front_radius(outward);
        let behind_front = 1.0 - smoothstep(front - FRONT_WIDTH, front, distance);
        // Nothing at the very middle, where the air comes straight down.
        let profile = smoothstep(0.0, 0.25 * front, distance)
            * (OUTFLOW_MIDDLE
                + (1.0 - OUTFLOW_MIDDLE) * smoothstep(0.15 * front, 0.85 * front, distance));
        let squall = cell.outflow() * behind_front * profile;
        let outflow = outward * (cell.outflow_speed() * squall);

        let ahead = (distance - front).max(0.0);
        let lull = INFLOW_LULL
            * cell.outflow()
            * (1.0 - behind_front)
            * (1.0 - smoothstep(0.0, INFLOW_REACH, ahead));

        let cooling = -cell.cold_pool_depth()
            * cell.cold_pool()
            * (1.0 - smoothstep(front - COOLING_WIDTH, front, distance));

        let base = cell.presence()
            * (1.0 - smoothstep(BASE_EDGE.0 * radius, BASE_EDGE.1 * radius, distance));
        let anvil =
            cell.anvil_presence() * (1.0 - smoothstep(ANVIL_EDGE, 1.0, cell.anvil_distance(at)));
        Self {
            rain,
            outflow,
            squall,
            lull,
            cooling,
            cover: base.max(anvil),
            gloom: (1.0 - (1.0 - ANVIL_GLOOM) * anvil) * (1.0 - (1.0 - CORE_GLOOM) * base),
        }
    }

    /// Two cells at one place: their rain and winds add, the colder pool
    /// and the darker cloud win.
    pub fn with(self, other: Self) -> Self {
        Self {
            rain: self.rain + other.rain,
            outflow: self.outflow + other.outflow,
            squall: self.squall.max(other.squall),
            lull: self.lull.max(other.lull),
            cooling: self.cooling.min(other.cooling),
            cover: self.cover.max(other.cover),
            gloom: self.gloom.min(other.gloom),
        }
    }

    /// The cloud cover overhead: the weather's, closed by the storm's
    /// cloud.
    pub fn cover_over(&self, cover: f32) -> f32 {
        let cover = cover.clamp(0.0, 1.0);
        cover + (1.0 - cover) * self.cover
    }

    /// Every cell's passage at `at`.
    pub fn at(cells: &[StormCell], at: Vec2) -> Self {
        cells
            .iter()
            .map(|cell| Self::of(cell, at))
            .fold(Self::default(), Self::with)
    }
}

impl StormCell {
    /// Distance of the gust front from the cell's middle towards the unit
    /// direction `outward`, metres.
    pub fn front_radius(&self, outward: Vec2) -> f32 {
        let ahead = 0.5 + 0.5 * outward.dot(self.heading());
        let spread = FRONT_SPREAD_BEHIND + (FRONT_SPREAD_AHEAD - FRONT_SPREAD_BEHIND) * ahead;
        self.radius * (FRONT_START + spread * self.outflow_spread())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A strong cell at the origin heading east at 10 m/s, at a phase.
    fn cell(phase: f32) -> StormCell {
        StormCell {
            position: Vec2::ZERO,
            velocity: Vec2::new(10.0, 0.0),
            age: phase * 2_400.0,
            life: 2_400.0,
            intensity: 0.9,
            radius: 3_000.0,
            top: 10_000.0,
            seed: 1,
        }
    }

    /// The passage at a point `ahead` metres along the cell's path.
    fn ahead(cell: &StormCell, ahead: f32) -> Passage {
        Passage::of(cell, Vec2::new(ahead, 0.0))
    }

    #[test]
    fn a_cell_arrives_in_order() {
        let cell = cell(0.5);
        // Far ahead: nothing.
        assert_eq!(ahead(&cell, 40_000.0), Passage::default());
        // Under the anvil, ahead of the front: dark, still dry and warm,
        // and the wind has eased.
        let anvil = ahead(&cell, 9_000.0);
        assert!(anvil.cover > 0.9 && anvil.gloom < 0.7, "{anvil:?}");
        assert_eq!((anvil.rain, anvil.cooling), (0.0, 0.0));
        assert_eq!(anvil.outflow, Vec2::ZERO);
        assert!(anvil.lull > 0.2);
        // Behind the gust front, ahead of the rain: a cold wind out of
        // the storm.
        let front = cell.front_radius(Vec2::X);
        let gust = ahead(&cell, front - 400.0);
        assert!(gust.outflow.x > 0.8 * cell.outflow_speed(), "{gust:?}");
        assert!(gust.cooling < -1.0 && gust.rain == 0.0, "{gust:?}");
        assert_eq!(gust.lull, 0.0);
        // The core: heavy rain, the darkest sky, the full drop.
        let core = ahead(&cell, 0.0);
        assert!(core.rain > 50.0 && core.gloom < 0.25, "{core:?}");
        assert!((core.cooling + cell.cold_pool_depth()).abs() < 1e-3);
        // The front leads the rain by minutes.
        let rain_edge = RAIN_CORE.1 * cell.radius;
        let lead = (front - rain_edge) / cell.velocity.length();
        assert!((120.0..600.0).contains(&lead), "{lead} s");
    }

    #[test]
    fn nothing_steps_as_a_cell_passes() {
        for phase in [0.1, 0.3, 0.5, 0.8] {
            let cell = cell(phase);
            // One second of the cell's travel at a time.
            let mut previous = ahead(&cell, 30_000.0);
            let mut x = 30_000.0;
            while x > -30_000.0 {
                x -= 10.0;
                let now = ahead(&cell, x);
                assert!((now.rain - previous.rain).abs() < 0.6, "{x}");
                assert!((now.outflow - previous.outflow).length() < 1.2, "{x}");
                assert!((now.cooling - previous.cooling).abs() < 0.1, "{x}");
                assert!((now.cover - previous.cover).abs() < 0.02, "{x}");
                assert!((now.gloom - previous.gloom).abs() < 0.02, "{x}");
                assert!((now.lull - previous.lull).abs() < 0.05, "{x}");
                previous = now;
            }
        }
    }

    #[test]
    fn a_building_cell_is_only_cloud() {
        let cell = cell(0.12);
        let under = ahead(&cell, 0.0);
        assert!(under.cover > 0.9);
        assert_eq!((under.rain, under.cooling, under.squall), (0.0, 0.0, 0.0));
    }

    #[test]
    fn cells_add_up() {
        let (a, b) = (cell(0.5), cell(0.5));
        let both = Passage::at(&[a, b], Vec2::ZERO);
        let one = Passage::of(&a, Vec2::ZERO);
        assert_eq!(both.rain, 2.0 * one.rain);
        assert_eq!(both.gloom, one.gloom);
        assert_eq!(Passage::at(&[], Vec2::ZERO), Passage::default());
    }
}
