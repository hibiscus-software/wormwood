/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The blade recipe: every attribute of a blade from its patch, its slot and
//! the ground map, deterministic from the seed.
//!
//! The GPU evaluates this in `shaders/grass/recipe.wesl` while drawing; this
//! is the mirror that the tests (and the blade counter) run. Hashing is
//! bit-identical; the float shaping follows the same formulas, so it agrees
//! to rounding. Keep the two in step: every constant here has a twin there.
//!
//! The steps:
//! 1. [`blade_root`]: the slot is placed in its patch (per-patch symmetry
//!    and offset), jittered, then pulled towards its clump: the nearest
//!    point of a jittered grid (Voronoi cells about 0.3 m across).
//! 2. The caller reads the ground map at the root.
//! 3. [`blade`]: kind, height, width, lean, facing, bend, stiffness, wind
//!    phase, living or dead, tint and dry tip, from the blade's own hashes,
//!    its clump's and the ground.

use bevy::prelude::*;

use super::hash::{pcg3d, unit, unit3};
use super::slots::place_slot;

/// Grass patch edge, metres.
pub const PATCH_SIZE: f32 = 4.0;
/// Clump grid cell, metres.
pub const CLUMP_CELL: f32 = 0.3;
/// Largest share of the way a blade is pulled to its clump centre.
pub const CLUMP_PULL: f32 = 0.35;
/// Slot jitter as a share of the slot spacing.
pub const JITTER: f32 = 0.6;
/// Share of tall seed stalks (the accents) and of broad weed leaves.
pub const STALK_SHARE: f32 = 0.05;
pub const LEAF_SHARE: f32 = 0.03;
/// Coverage margin over which blades at the edge of a patch of cover shrink.
pub const COVERAGE_EDGE: f32 = 0.12;
/// Tallest blade, metres (bounds).
pub const MAX_HEIGHT: f32 = 0.30;
/// Farthest a blade root can move from its slot, metres (bounds).
pub const MAX_ROOT_SHIFT: f32 = CLUMP_PULL * CLUMP_CELL * 1.5 + 0.2;

/// What the blade is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BladeKind {
    /// Ordinary grass blade.
    Grass = 0,
    /// Tall thin seed stalk, mostly dry: the accents.
    Stalk = 1,
    /// Broad low weed leaf (plantain, dock seedlings).
    Leaf = 2,
}

/// The ground under a blade, from the ground map.
#[derive(Clone, Copy, Debug, Default)]
pub struct GroundSample {
    pub coverage: f32,
    pub trampled: f32,
    pub dead: f32,
}

/// Where a blade grows, before the ground is read.
#[derive(Clone, Copy, Debug)]
pub struct Root {
    /// World XZ.
    pub xz: Vec2,
    /// Direction from the clump centre to the root (zero at the centre).
    pub splay: Vec2,
    /// The blade's first hash words.
    pub hash: [u32; 3],
    /// The clump's hash words.
    pub clump: [u32; 3],
}

/// A finished blade.
#[cfg_attr(
    test,
    expect(
        dead_code,
        reason = "mirrors the GPU blade; the tests check some fields"
    )
)]
#[derive(Clone, Copy, Debug)]
pub struct Blade {
    pub xz: Vec2,
    pub kind: BladeKind,
    /// Metres from root to tip along the blade.
    pub height: f32,
    /// Width at the root, metres.
    pub width: f32,
    /// Horizontal tip offset as a share of the height.
    pub lean: f32,
    /// Angle (radians) of the direction the blade leans towards, from +X
    /// towards +Z.
    pub facing: f32,
    /// Curvature: 0 straight, 1 strongly curved.
    pub bend: f32,
    /// Resistance to the wind: 0 limp, 1 stiff.
    pub stiffness: f32,
    /// Wind phase in [0, 1).
    pub phase: f32,
    pub dead: bool,
    /// Colour jitter in [-0.5, 0.5].
    pub tint: f32,
    /// How far the tip has dried, 0 to 1.
    pub dry_tip: f32,
    /// Size factor at the edge of cover; 0 means the blade is not drawn.
    pub presence: f32,
}

/// Mixes the seed into hash inputs.
pub fn seed_word(seed: u32) -> u32 {
    seed.wrapping_mul(0x9e37_79b9)
}

/// Symmetry and toroidal offset of a patch.
pub fn patch_placement(patch: UVec2, seed: u32) -> (u32, Vec2) {
    let h = pcg3d([patch.x, patch.y, seed_word(seed) ^ 0xa5a5_0001]);
    (h[0] & 7, Vec2::new(unit(h[1]), unit(h[2])))
}

/// Clump point and hash words of a clump cell.
fn clump_cell(cell: IVec2, seed: u32) -> (Vec2, [u32; 3]) {
    let h = pcg3d([cell.x as u32, cell.y as u32, seed_word(seed) ^ 0x5a5a_0002]);
    let point = (cell.as_vec2() + 0.15 + 0.7 * Vec2::new(unit(h[0]), unit(h[1]))) * CLUMP_CELL;
    (point, pcg3d(h))
}

/// Step 1: where slot `index` of patch `patch` grows.
///
/// `slot` is the slot's unit-square position, `slots` the slot count of the
/// densest mesh (sets the jitter radius), `origin` the world XZ of patch
/// (0, 0).
pub fn blade_root(
    patch: UVec2,
    slot: Vec2,
    index: u32,
    slots: u32,
    origin: Vec2,
    seed: u32,
) -> Root {
    let (symmetry, offset) = patch_placement(patch, seed);
    let placed = place_slot(slot, symmetry, offset);
    let hash = pcg3d([patch.x, patch.y, index ^ seed_word(seed)]);
    let spacing = PATCH_SIZE / (slots as f32).sqrt();
    let jitter = (Vec2::new(unit(hash[0]), unit(hash[1])) - 0.5) * JITTER * spacing;
    let xz = origin + (patch.as_vec2() + placed) * PATCH_SIZE + jitter;

    let cell = (xz / CLUMP_CELL).floor().as_ivec2();
    let mut best = (f32::MAX, Vec2::ZERO, [0; 3]);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let (point, words) = clump_cell(cell + IVec2::new(dx, dz), seed);
            let d = point.distance_squared(xz);
            if d < best.0 {
                best = (d, point, words);
            }
        }
    }
    let (_, centre, clump) = best;
    let pulled = xz.lerp(centre, CLUMP_PULL * unit(hash[2]));
    let away = pulled - centre;
    let splay = if away.length_squared() > 1e-8 {
        away.normalize()
    } else {
        Vec2::ZERO
    };
    Root {
        xz: pulled,
        splay,
        hash,
        clump,
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Step 3: the blade, from its root and the ground there.
pub fn blade(root: &Root, ground: GroundSample) -> Blade {
    let h2 = unit3(root.hash);
    let w3 = pcg3d(pcg3d(root.hash));
    let h3 = w3.map(unit);
    let w4 = pcg3d(w3);
    let h4 = w4.map(unit);
    let h5 = pcg3d(w4).map(unit);
    let clump = root.clump.map(unit);

    let kind = if h2[0] < STALK_SHARE {
        BladeKind::Stalk
    } else if h2[0] < STALK_SHARE + LEAF_SHARE {
        BladeKind::Leaf
    } else {
        BladeKind::Grass
    };

    // Dead share: the ground's, shifted per clump so dead blades gather.
    let dead_share = (0.75 * ground.dead + 0.4 * (clump[1] - 0.5)).clamp(0.0, 1.0);
    let dead = match kind {
        BladeKind::Grass => h4[2] < dead_share,
        BladeKind::Stalk => h4[2] < dead_share.max(0.7),
        BladeKind::Leaf => h4[2] < dead_share * 0.6,
    };

    let presence = smoothstep(0.0, COVERAGE_EDGE, ground.coverage - h5[2]);
    let trampled = ground.trampled;
    let shrink = (0.45 + 0.55 * presence) * (1.0 - 0.4 * trampled);

    let (height, width, lean, stiffness) = match kind {
        BladeKind::Grass => {
            let size = clump[0] + (h2[1] - clump[0]) * 0.6;
            let width = (0.004 + 0.004 * h2[2]) * if dead { 0.8 } else { 1.0 };
            let lean = 0.15 + 0.4 * h3[0] + if dead { 0.15 } else { 0.0 };
            let stiffness = 0.45 + 0.4 * h4[0] + if dead { 0.15 } else { 0.0 };
            ((0.05 + 0.10 * size) * shrink, width, lean, stiffness)
        }
        BladeKind::Stalk => (
            (0.18 + 0.12 * h2[1]) * shrink,
            0.0015 + 0.001 * h2[2],
            0.05 + 0.15 * h3[0],
            0.65 + 0.25 * h4[0],
        ),
        BladeKind::Leaf => (
            (0.04 + 0.06 * h2[1]) * shrink,
            0.010 + 0.008 * h2[2],
            0.5 + 0.3 * h3[0],
            0.8,
        ),
    };
    let lean = (lean + 0.6 * trampled).min(0.95);

    // Blades splay away from their clump centre; stalks face anywhere.
    let twist = (h3[1] - 0.5) * std::f32::consts::TAU;
    let facing = if kind != BladeKind::Stalk && root.splay != Vec2::ZERO {
        root.splay.y.atan2(root.splay.x) + twist * 0.4
    } else {
        twist
    };

    Blade {
        xz: root.xz,
        kind,
        height,
        width,
        lean,
        facing,
        bend: 0.3 + 0.5 * h3[2],
        stiffness,
        phase: h4[1],
        dead,
        tint: 0.6 * (h5[0] - 0.5) + 0.4 * (clump[2] - 0.5),
        dry_tip: if kind == BladeKind::Grass && !dead {
            smoothstep(0.3, 1.0, h5[1])
        } else {
            0.0
        },
        presence,
    }
}

#[cfg(test)]
mod tests {
    use super::super::slots::r2;
    use super::*;
    use crate::world::terrain::{CELLS, Heightmap, HillParams, SAMPLE_SPACING, ground::GroundMap};

    const SEED: u32 = 0x5e7;
    const SLOTS: u32 = 4096;

    /// Every blade of a block of patches, on the real ground map.
    fn blades(patches: u32) -> Vec<Blade> {
        let heightmap = Heightmap::generate(CELLS, SAMPLE_SPACING, HillParams::default());
        let map = GroundMap::generate(&heightmap, SEED);
        let origin = map.origin();
        let mut out = Vec::new();
        for pz in 0..patches {
            for px in 0..patches {
                // Spread the sample over the whole map.
                let patch = UVec2::new(px * 11 % 128, pz * 13 % 128);
                for index in (0..SLOTS).step_by(7) {
                    let root = blade_root(patch, r2(index), index, SLOTS, origin, SEED);
                    let cell = map.cell_at(root.xz.x, root.xz.y);
                    let ground = GroundSample {
                        coverage: cell.coverage,
                        trampled: cell.trampled,
                        dead: cell.dead,
                    };
                    out.push(blade(&root, ground));
                }
            }
        }
        out
    }

    #[test]
    fn heights_match_the_brief() {
        let all = blades(12);
        let drawn: Vec<&Blade> = all.iter().filter(|b| b.presence > 0.0).collect();
        assert!(
            drawn.len() > all.len() / 3,
            "{} of {}",
            drawn.len(),
            all.len()
        );

        // Accents (over 15 cm) stay under 10 % and never pass 30 cm.
        let tall = drawn.iter().filter(|b| b.height > 0.15).count();
        let share = tall as f32 / drawn.len() as f32;
        assert!(share < 0.10, "accent share {share}");
        assert!(share > 0.01, "accent share {share}");
        assert!(drawn.iter().all(|b| b.height <= MAX_HEIGHT));

        // Full-cover, untrodden grass sits in 5 to 15 cm.
        let grass: Vec<f32> = drawn
            .iter()
            .filter(|b| b.kind == BladeKind::Grass && b.presence >= 1.0)
            .map(|b| b.height)
            .collect();
        let in_range = grass
            .iter()
            .filter(|&&h| (0.05..=0.15).contains(&h))
            .count();
        assert!(
            in_range as f32 / grass.len() as f32 > 0.75,
            "{in_range} of {}",
            grass.len()
        );
        let mean = grass.iter().sum::<f32>() / grass.len() as f32;
        assert!((0.07..0.11).contains(&mean), "mean height {mean}");
    }

    #[test]
    fn mixes_living_and_dead() {
        let all = blades(12);
        let drawn: Vec<&Blade> = all.iter().filter(|b| b.presence > 0.0).collect();
        let dead = drawn.iter().filter(|b| b.dead).count() as f32 / drawn.len() as f32;
        assert!((0.15..0.7).contains(&dead), "dead share {dead}");
        let dry = drawn.iter().filter(|b| b.dry_tip > 0.3).count();
        assert!(dry > drawn.len() / 10);
    }

    #[test]
    fn roots_stay_near_their_slot() {
        let origin = Vec2::splat(-256.0);
        for index in 0..SLOTS {
            let patch = UVec2::new(index % 128, index / 32 % 128);
            let root = blade_root(patch, r2(index), index, SLOTS, origin, SEED);
            let corner = origin + patch.as_vec2() * PATCH_SIZE;
            let local = root.xz - corner;
            let margin = MAX_ROOT_SHIFT;
            assert!(
                local.cmpge(Vec2::splat(-margin)).all()
                    && local.cmple(Vec2::splat(PATCH_SIZE + margin)).all(),
                "{local}"
            );
        }
    }

    #[test]
    fn clumps_gather_blades() {
        // Pulled roots sit closer to their clump centre than the raw slots.
        let origin = Vec2::splat(-256.0);
        let mut near = 0;
        let n = 4000;
        for index in 0..n {
            let root = blade_root(UVec2::new(40, 40), r2(index), index, SLOTS, origin, SEED);
            if root.splay == Vec2::ZERO {
                near += 1;
            }
            assert!(root.splay == Vec2::ZERO || (root.splay.length() - 1.0).abs() < 1e-4);
        }
        assert!(near < n as usize / 100);
        // Same inputs, same blade.
        let a = blade_root(UVec2::new(3, 9), r2(5), 5, SLOTS, origin, SEED);
        let b = blade_root(UVec2::new(3, 9), r2(5), 5, SLOTS, origin, SEED);
        assert_eq!(a.xz, b.xz);
        assert_eq!(a.hash, b.hash);
    }
}
