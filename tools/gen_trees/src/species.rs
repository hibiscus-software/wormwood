/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Species files: `assets/models/vegetation/species/<name>.ron`.
//!
//! Lengths are metres, angles degrees. Angles of a branch are measured from
//! its parent's direction of growth: 0 follows the parent, 90 stands square
//! to it.

use serde::Deserialize;

#[derive(Deserialize, Clone, Debug)]
pub struct Species {
    /// File stem and output folder, e.g. `silver_birch`.
    pub name: String,
    /// Bark and leaf texture sets (names resolved by the game's materials).
    pub bark: String,
    pub leaf: String,
    /// Real width and height of one repeat of the bark scan, metres.
    pub bark_size: (f32, f32),
    pub ages: Vec<Age>,
    /// Stems rising from one root (1 for a tree, several for hazel).
    #[serde(default = "one")]
    pub stems: u32,
    /// Outward lean of the extra stems of a multi-stemmed plant.
    #[serde(default)]
    pub stem_spread: f32,
    pub trunk: Trunk,
    /// Branch orders, outermost last: scaffold limbs, branches, twigs.
    pub levels: Vec<Level>,
    pub leaves: Leaves,
}

fn one() -> u32 {
    1
}

/// One growth stage of the species.
#[derive(Deserialize, Clone, Debug)]
pub struct Age {
    pub name: String,
    pub height: f32,
    /// Trunk radius at breast height.
    pub radius: f32,
    /// Share of the trunk below the first living branch.
    pub bare: f32,
    /// How many of `levels` this age grows.
    pub depth: usize,
    /// Scales every level's branch count.
    pub density: f32,
    /// Variants (seeds) built for this age.
    pub variants: u32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Trunk {
    /// Radius at the top over radius at breast height.
    pub tip: f32,
    /// Above 1 the trunk holds its girth and narrows near the top (pine);
    /// below 1 it narrows early.
    pub taper: f32,
    /// Extra radius at the ground, as a share of the radius.
    pub flare: f32,
    /// Sideways wander per metre of height.
    pub wobble: f32,
    /// Lean of the whole trunk, degrees from vertical (up to this much).
    pub lean: f32,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Crown {
    /// Longest limbs low: spruce-like cone.
    Conical,
    /// Longest limbs in the middle.
    Round,
    /// Longest limbs low, top rounded: open-grown oak.
    Dome,
    /// Much the same length all the way up.
    Column,
    /// Longest limbs high: a stand pine's umbrella.
    Umbrella,
}

impl Crown {
    /// Limb length (0 to 1) at `t`, 0 at the crown base and 1 at the top.
    pub fn length_at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Crown::Conical => 0.2 + 0.8 * (1.0 - t),
            Crown::Round => 0.25 + 0.75 * (std::f32::consts::PI * t).sin(),
            Crown::Dome => 0.3 + 0.7 * (1.0 - t * t).max(0.0).sqrt(),
            Crown::Column => 0.75 + 0.25 * (std::f32::consts::PI * t).sin(),
            Crown::Umbrella => 0.3 + 0.7 * (std::f32::consts::PI * t.powf(1.6)).sin().max(0.0),
        }
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct Level {
    /// Branches per metre of parent (before the age's `density`).
    pub per_metre: f32,
    /// Branches leaving one point (pine whorls); 1 for the usual spiral.
    #[serde(default = "one")]
    pub whorl: u32,
    /// Share of the parent, from its base, that bears none of these.
    pub start: f32,
    /// Angle from the parent at the parent's base and at its tip.
    pub angle: (f32, f32),
    pub angle_spread: f32,
    /// Turn about the parent between successive branches.
    pub turn: f32,
    /// Length over the parent's length (level 1: over the tree's height),
    /// before the crown shape and the fall-off towards the parent's tip.
    pub length: f32,
    pub length_spread: f32,
    /// Crown shape; used by the first level only.
    #[serde(default = "round")]
    pub crown: Crown,
    /// Radius over the parent's radius where it leaves, at most.
    pub radius: f32,
    /// Bend towards the sky per metre (negative: towards the ground).
    pub rise: f32,
    /// Extra bend towards the ground per metre, growing to the tip:
    /// the weight of the branch, or a weeping habit.
    pub droop: f32,
    /// Random change of direction per metre.
    pub wobble: f32,
    /// Stiffness in wind, 1 for an oak limb.
    pub stiffness: f32,
}

fn square() -> f32 {
    1.0
}

fn round() -> Crown {
    Crown::Round
}

#[derive(Deserialize, Clone, Debug)]
pub struct Leaves {
    /// Leaves (or needle sprays) per metre of twig.
    pub per_metre: f32,
    /// How many of the outermost levels carry leaves.
    pub on_levels: usize,
    /// Blade length and its spread.
    pub length: f32,
    pub length_spread: f32,
    /// Stalk length over blade length.
    pub stalk: f32,
    /// Half width over length at stations along the blade, base to tip.
    /// The outline the texture's alpha is cut to; teeth are in the alpha.
    pub profile: Vec<(f32, f32)>,
    /// Angle between leaf and twig.
    pub angle: f32,
    /// Turn about the twig between leaves: 180 alternate, 137.5 spiral.
    pub turn: f32,
    /// How far the blade hangs towards the ground, 0 to 1.
    pub hang: f32,
    /// Fold along the midrib, degrees each side.
    pub fold: f32,
    /// Cells of the leaf atlas (columns, rows); a leaf takes one at random.
    pub atlas: (u32, u32),
    /// Width of an atlas cell over the blade length it holds: 1 for a round
    /// leaf, 0.25 for a willow's. `tools/compress_textures` builds the atlas
    /// from the same number (its `leaves` jobs read this file).
    #[serde(default = "square")]
    pub span: f32,
    /// Response to wind, 1 for birch.
    pub flutter: f32,
    /// With a spray, a card is not one leaf but a twig of them, `length`
    /// long: `tools/compress_textures` composes it in the atlas cell from
    /// the scan's leaves (its `leaves::Spray`; the fields are documented
    /// there), and `profile` is then the outline of one of those leaves.
    #[serde(default)]
    pub spray: Option<Spray>,
}

/// See `tools/compress_textures/src/leaves.rs`; only its presence matters
/// to the generator.
#[derive(Deserialize, Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct Spray {
    pub count: usize,
    pub leaf: f32,
    pub angle: f32,
    pub stem: f32,
    pub stalk: f32,
}

impl Leaves {
    /// Half width over length of the card at `t` along it: the leaf's
    /// outline, or for a spray the cell, narrowed to the stem at its base.
    pub fn card_half_width(&self, t: f32) -> f32 {
        if self.spray.is_none() {
            return self.half_width(t);
        }
        let full = self.span * 0.5 / crate::mesh::LEAF_MARGIN;
        full * (0.3 + 0.7 * (t / 0.25).min(1.0))
    }

    /// Half width over length at `t` along the blade.
    pub fn half_width(&self, t: f32) -> f32 {
        let p = &self.profile;
        if p.is_empty() {
            return 0.5;
        }
        if t <= p[0].0 {
            return p[0].1;
        }
        for pair in p.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if t <= b.0 {
                let k = (t - a.0) / (b.0 - a.0).max(1e-6);
                return a.1 + (b.1 - a.1) * k;
            }
        }
        p[p.len() - 1].1
    }
}

impl Species {
    pub fn parse(text: &str) -> Result<Self, String> {
        let species: Species = ron::from_str(text).map_err(|e| e.to_string())?;
        species.check()?;
        Ok(species)
    }

    fn check(&self) -> Result<(), String> {
        let fail = |what: &str| Err(format!("{}: {what}", self.name));
        if self.ages.is_empty() {
            return fail("no ages");
        }
        if self.stems == 0 {
            return fail("stems must be at least 1");
        }
        if !(self.bark_size.0 > 0.0 && self.bark_size.1 > 0.0) {
            return fail("bark_size must be positive");
        }
        for age in &self.ages {
            if age.depth > self.levels.len() {
                return fail("an age's depth exceeds the number of levels");
            }
            if !(age.height > 0.0 && age.radius > 0.0 && (0.0..0.95).contains(&age.bare)) {
                return fail("an age has an impossible height, radius or bare share");
            }
        }
        for level in &self.levels {
            if !(level.per_metre > 0.0 && level.length > 0.0 && level.whorl >= 1) {
                return fail("a level has no branches or no length");
            }
            if !(0.0..1.0).contains(&level.start) || !(0.0..=1.0).contains(&level.radius) {
                return fail("a level's start or radius is out of range");
            }
        }
        if self.leaves.atlas.0 == 0 || self.leaves.atlas.1 == 0 {
            return fail("leaf atlas needs at least one cell");
        }
        let widest = self.leaves.profile.iter().map(|p| p.1).fold(0.0, f32::max);
        if self.leaves.spray.is_none() && widest * crate::mesh::LEAF_MARGIN > self.leaves.span * 0.5
        {
            return fail("leaf profile is wider than its atlas cell (`span`)");
        }
        if self.leaves.profile.windows(2).any(|p| p[1].0 <= p[0].0) {
            return fail("leaf profile stations must increase");
        }
        Ok(())
    }
}
