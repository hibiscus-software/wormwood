/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! How much grass is drawn: density, how it thins with distance, LOD
//! switches and the shadow range, from the quality tier's budget.
//!
//! The thinning is a *fraction* of the slots drawn at a distance: 1 out to
//! `near`, then falling as `near / d`, which keeps the number of blades per
//! pixel roughly even, then easing to 0 over the last part of the range.
//! A blade with rank r (its slot index over the slot count) is drawn while
//! the fraction exceeds r, growing in over `FADE_BAND` so nothing pops. The
//! shader evaluates the same function (`density_fraction` in
//! `shaders/grass/lod.wesl`).

use bevy::prelude::*;

use super::generation::{recipe::PATCH_SIZE, slots::LOD_VERTICES};
use crate::core::GraphicsQuality;

/// A blade grows from nothing at fraction = rank to full size at fraction =
/// rank * (1 + FADE_BAND).
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "CPU mirror of lod.wesl for tests")
)]
pub const FADE_BAND: f32 = 0.3;
/// Share of the range over which the far edge fades out.
pub const FAR_FADE: f32 = 0.3;
/// Widest a thinned blade grows to make up for its missing neighbours.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "CPU mirror of lod.wesl for tests")
)]
pub const MAX_WIDEN: f32 = 3.0;

/// The active grass budget.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct GrassSettings {
    /// Blades per square metre at full density.
    pub density: f32,
    /// Radius of full density, metres.
    pub near: f32,
    /// Far limit, metres.
    pub distance: f32,
    /// Blades within this distance cast shadows, metres.
    pub shadow_distance: f32,
    /// Distances at which blades drop to 7 and then 3 vertices.
    pub lod_distances: [f32; 2],
}

impl GrassSettings {
    pub fn for_quality(quality: GraphicsQuality) -> Self {
        let budget = quality.budget();
        Self {
            density: budget.grass_density,
            near: budget.grass_near,
            distance: budget.grass_distance,
            shadow_distance: budget.grass_shadow_distance,
            // 15 vertices while a blade spans many pixels, 7 at mid range,
            // 3 where blades are a few pixels tall.
            lod_distances: [budget.grass_near * 1.2, budget.grass_near * 4.0],
        }
    }

    /// Slots per patch: the densest mesh.
    pub fn slots(&self) -> u32 {
        (self.density * PATCH_SIZE * PATCH_SIZE).round() as u32
    }

    /// Share of slots drawn at `distance` metres from the camera.
    pub fn fraction(&self, distance: f32) -> f32 {
        let thin = (self.near / distance.max(1e-3)).min(1.0);
        let fade_start = self.distance * (1.0 - FAR_FADE);
        thin * (1.0 - smoothstep(fade_start, self.distance, distance))
    }

    /// Size factor of a blade of `rank` at `fraction`: 0 hidden, 1 full.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "CPU mirror of lod.wesl for tests")
    )]
    pub fn presence(rank: f32, fraction: f32) -> f32 {
        smoothstep(rank, rank * (1.0 + FADE_BAND) + 1e-4, fraction)
    }

    /// Width factor at `fraction`: thinned blades widen to keep the cover.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "CPU mirror of lod.wesl for tests")
    )]
    pub fn widen(fraction: f32) -> f32 {
        (1.0 / fraction.max(1e-4).sqrt()).min(MAX_WIDEN)
    }

    /// Vertices per blade for a patch whose nearest point is `distance`
    /// metres away.
    pub fn lod_vertices(&self, distance: f32) -> u32 {
        if distance < self.lod_distances[0] {
            LOD_VERTICES[0]
        } else if distance < self.lod_distances[1] {
            LOD_VERTICES[1]
        } else {
            LOD_VERTICES[2]
        }
    }

    /// Slots needed by a patch whose nearest point is `distance` away: every
    /// slot past this has rank above the fraction anywhere in the patch, so
    /// it is fully faded. Rounded up to a power-of-two share of the full
    /// count so few meshes are needed.
    pub fn lod_slots(&self, distance: f32) -> u32 {
        let full = self.slots();
        let needed = self.fraction(distance);
        let mut share = 1.0;
        while share * 0.5 >= needed && share > 1.0 / 256.0 {
            share *= 0.5;
        }
        ((full as f32 * share).ceil() as u32).max(1)
    }
}

pub(super) fn build(app: &mut App) {
    app.insert_resource(GrassSettings::for_quality(GraphicsQuality::default()))
        .add_systems(
            PreUpdate,
            follow_quality.run_if(resource_exists_and_changed::<GraphicsQuality>),
        );
}

fn follow_quality(quality: Res<GraphicsQuality>, mut settings: ResMut<GrassSettings>) {
    settings.set_if_neq(GrassSettings::for_quality(*quality));
}

pub(crate) fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_tier() -> impl Iterator<Item = GrassSettings> {
        [
            GraphicsQuality::Low,
            GraphicsQuality::Medium,
            GraphicsQuality::High,
            GraphicsQuality::Ultra,
        ]
        .into_iter()
        .map(GrassSettings::for_quality)
    }

    #[test]
    fn fraction_thins_smoothly_to_zero() {
        for s in every_tier() {
            assert_eq!(s.fraction(0.0), 1.0);
            assert_eq!(s.fraction(s.near), 1.0);
            assert_eq!(s.fraction(s.distance), 0.0);
            let mut last = 1.0;
            for i in 1..1000 {
                let f = s.fraction(s.distance * i as f32 / 1000.0);
                assert!(f <= last + 1e-6 && last - f < 0.02, "jump at {i}");
                last = f;
            }
        }
    }

    #[test]
    fn dropped_slots_are_already_faded() {
        // A patch's mesh holds every slot that is visible anywhere in it.
        for s in every_tier() {
            let full = s.slots() as f32;
            for i in 0..400 {
                let near = s.distance * i as f32 / 400.0;
                let kept = s.lod_slots(near);
                let first_dropped_rank = (kept as f32 + 0.5) / full;
                // Farther points of the patch only see a smaller fraction.
                assert!(
                    GrassSettings::presence(first_dropped_rank, s.fraction(near)) == 0.0
                        || kept == s.slots(),
                    "slot {kept} still shows at {near} m"
                );
            }
        }
    }

    #[test]
    fn presence_and_widening() {
        assert_eq!(GrassSettings::presence(0.5, 0.4), 0.0);
        assert_eq!(GrassSettings::presence(0.5, 0.7), 1.0);
        assert!(GrassSettings::presence(0.5, 0.57) > 0.0);
        assert_eq!(GrassSettings::widen(1.0), 1.0);
        assert_eq!(GrassSettings::widen(0.0), MAX_WIDEN);
    }

    #[test]
    fn lod_vertices_fall_with_distance() {
        let s = GrassSettings::for_quality(GraphicsQuality::High);
        assert_eq!(s.lod_vertices(1.0), 15);
        assert_eq!(s.lod_vertices(s.lod_distances[0] + 0.1), 7);
        assert_eq!(s.lod_vertices(s.distance), 3);
    }
}
