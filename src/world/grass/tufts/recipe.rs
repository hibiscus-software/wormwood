/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The tuft recipe: what stands in a slot of a tuft patch. Mirror of
//! `shaders/grass/tuft_recipe.wesl` (this side is what the tests run): keep
//! every constant and formula in step with it.
//!
//! A patch is 16 m square and has three classes of slot, each on its own
//! R2 sequence: the tall seeding grass, the flowers and the leafy tufts. A
//! slot stands where the field (`super::field`) gives its class a share
//! larger than the slot's rank and the ground map gives the grass cover.
//! Flowers stand in groups: 3 m cells, a share of which hold one kind.

#![cfg_attr(
    not(test),
    expect(dead_code, reason = "CPU mirror of tuft_recipe.wesl, run by the tests")
)]

use bevy::prelude::*;

use super::field::TuftField;
use crate::world::{
    grass::generation::{
        hash::{pcg3d, unit},
        slots::{place_slot, r2},
    },
    terrain::ground::GroundMap,
};

/// Side of a tuft patch, metres.
pub const TUFT_PATCH: f32 = 16.0;
/// Seed of the tufts, apart from the blades'.
pub const TUFT_SEED: u32 = 0x7af7;
/// How far a slot is moved off its place in the sequence, as a share of
/// the mean spacing of its class.
const JITTER: f32 = 0.7;
/// No tuft where the grass covers less of the ground than this.
pub const LEAST_COVER: f32 = 0.3;
/// How much larger the tall grass stands in a reed bed: the reed of the
/// banks and shallows, 1.9 to 2.8 m.
pub const REED_SCALE: f32 = 1.8;
/// Flowers: the side of a group's cell, metres, the share of cells that
/// hold a group, and what is left of the density outside the groups.
pub const GROUP_CELL: f32 = 3.0;
pub const GROUP_SHARE: f32 = 0.28;
pub const STRAY_SHARE: f32 = 0.05;

/// The three classes of slot, in the order of the mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Class {
    /// The tall seeding grass, seen from furthest.
    Tall = 0,
    Flower = 1,
    Leafy = 2,
}

impl Class {
    pub const ALL: [Self; 3] = [Self::Tall, Self::Flower, Self::Leafy];

    /// How large the model's pieces stand in the meadow.
    pub fn scale(self) -> f32 {
        match self {
            Self::Tall => 0.65,
            Self::Flower => 0.55,
            Self::Leafy => 0.45,
        }
    }
}

/// The pieces, in the order of the piece buffer (`super::pieces`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Kind {
    LeafyGrass = 0,
    FineGrass,
    BentGrass,
    DryStems,
    SeedStems,
    YellowFlowers,
    WhiteBlueFlowers,
    Poppies,
    TallWhole,
    TallLeft,
    TallRight,
}

impl Kind {
    pub const ALL: [Self; 11] = [
        Self::LeafyGrass,
        Self::FineGrass,
        Self::BentGrass,
        Self::DryStems,
        Self::SeedStems,
        Self::YellowFlowers,
        Self::WhiteBlueFlowers,
        Self::Poppies,
        Self::TallWhole,
        Self::TallLeft,
        Self::TallRight,
    ];

    /// The piece's file under `assets/models/meadow/`.
    pub fn name(self) -> &'static str {
        match self {
            Self::LeafyGrass => "leafy_grass",
            Self::FineGrass => "fine_grass",
            Self::BentGrass => "bent_grass",
            Self::DryStems => "dry_stems",
            Self::SeedStems => "seed_stems",
            Self::YellowFlowers => "yellow_flowers",
            Self::WhiteBlueFlowers => "white_blue_flowers",
            Self::Poppies => "poppies",
            Self::TallWhole => "tall_whole",
            Self::TallLeft => "tall_left",
            Self::TallRight => "tall_right",
        }
    }

    /// The kinds a class's slots can show: a flower slot whose plant is
    /// not in bloom shows dry stems.
    pub fn of(class: Class) -> &'static [Self] {
        match class {
            Class::Tall => &[Self::TallWhole, Self::TallLeft, Self::TallRight],
            Class::Flower => &[
                Self::YellowFlowers,
                Self::WhiteBlueFlowers,
                Self::Poppies,
                Self::DryStems,
            ],
            Class::Leafy => &[
                Self::LeafyGrass,
                Self::FineGrass,
                Self::BentGrass,
                Self::DryStems,
                Self::SeedStems,
            ],
        }
    }

    pub fn is_flower(self) -> bool {
        matches!(
            self,
            Self::YellowFlowers | Self::WhiteBlueFlowers | Self::Poppies
        )
    }
}

/// The share of each flower's plants in bloom on a day of the year:
/// yellow, white and blue, poppies. Straight ramps between four days
/// (first bloom, full, last full, over).
pub fn bloom(day_of_year: u32) -> [f32; 3] {
    const SEASONS: [[f32; 4]; 3] = [
        // Yellow composites: late May to mid September.
        [125.0, 150.0, 235.0, 262.0],
        // The white and blue ones linger into October.
        [130.0, 158.0, 240.0, 304.0],
        // Poppies: June and July, over by September.
        [140.0, 160.0, 215.0, 248.0],
    ];
    let day = day_of_year as f32;
    SEASONS.map(|[first, full, last, over]| {
        (((day - first) / (full - first)).min((over - day) / (over - last))).clamp(0.0, 1.0)
    })
}

fn seed_word(seed: u32) -> u32 {
    seed.wrapping_mul(0x9e37_79b9)
}

/// A slot before anything is asked of the ground: where it is and its
/// hash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub xz: Vec2,
    pub hash: [u32; 3],
    /// Its place in its class's order, 0 to 1: the lower, the sparser
    /// the stand it still belongs to.
    pub rank: f32,
}

/// Slot `index` of `class` in `patch`, of `slots` to the patch.
pub fn place(patch: UVec2, class: Class, index: u32, slots: u32, origin: Vec2) -> Placed {
    let seed = seed_word(TUFT_SEED);
    let c = class as u32;
    let ph = pcg3d([patch.x, patch.y, seed ^ (0xb7e1_0000 + c)]);
    let placed = place_slot(r2(index), ph[0] & 7, Vec2::new(unit(ph[1]), unit(ph[2])));
    let hash = pcg3d([patch.x, patch.y, (index | (c << 24)) ^ seed]);
    let spacing = TUFT_PATCH / (slots as f32).sqrt();
    let jitter = (Vec2::new(unit(hash[0]), unit(hash[1])) - 0.5) * JITTER * spacing;
    Placed {
        xz: origin + (patch.as_vec2() + placed) * TUFT_PATCH + jitter,
        hash,
        rank: (index as f32 + 0.5) / slots as f32,
    }
}

/// The furthest a slot stands outside its patch, metres.
pub fn max_shift(slots: u32) -> f32 {
    0.5 * JITTER * TUFT_PATCH / (slots.max(1) as f32).sqrt()
}

/// What stands in a slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuft {
    pub xz: Vec2,
    pub kind: Kind,
    /// Size against the model's.
    pub scale: f32,
    /// It stands in a reed bed, as reed.
    pub reed: bool,
    /// Radians round the vertical.
    pub yaw: f32,
    /// Its own place in the wind's sway, 0 to 1.
    pub phase: f32,
    /// -0.5 to 0.5: where in the palette its blades are.
    pub tint: f32,
}

/// The group of flowers a place belongs to: the kind (0 yellow, 1 white
/// and blue, 2 poppies) and whether the cell holds a group at all.
pub fn group(xz: Vec2) -> (u32, bool) {
    let cell = (xz / GROUP_CELL).floor().as_ivec2();
    let h = pcg3d([
        cell.x as u32,
        cell.y as u32,
        seed_word(TUFT_SEED) ^ 0xf10e_0003,
    ]);
    (h[1] % 3, unit(h[0]) < GROUP_SHARE)
}

/// The tuft of a placed slot, or none where nothing stands. `thin` is the
/// share of the stand left at the camera's distance (1 in the tests).
pub fn tuft(
    placed: Placed,
    class: Class,
    field: &TuftField,
    ground: &GroundMap,
    bloom: [f32; 3],
    thin: f32,
) -> Option<Tuft> {
    let cell = ground.cell_at(placed.xz.x, placed.xz.y);
    let reed = class == Class::Tall && field.reed_at(placed.xz);
    if cell.coverage < LEAST_COVER && !reed {
        return None;
    }
    let h2 = pcg3d(placed.hash);
    let h3 = pcg3d(h2);
    let mut share = field.shares_at(placed.xz)[class as usize] * thin;
    let (group_kind, grouped) = group(placed.xz);
    if class == Class::Flower && !grouped {
        share *= STRAY_SHARE;
    }
    if placed.rank >= share {
        return None;
    }
    let pick = unit(h2[0]);
    let kind = match class {
        Class::Tall => {
            if pick < 0.4 {
                Kind::TallWhole
            } else if pick < 0.7 {
                Kind::TallLeft
            } else {
                Kind::TallRight
            }
        }
        Class::Flower => {
            let flower = if grouped { group_kind } else { h2[2] % 3 };
            if unit(h2[1]) < bloom[flower as usize] {
                [Kind::YellowFlowers, Kind::WhiteBlueFlowers, Kind::Poppies][flower as usize]
            } else {
                Kind::DryStems
            }
        }
        Class::Leafy => {
            // Bent grass likes the damp.
            let bent = 0.15 + 0.3 * cell.wetness;
            let p = pick * (0.85 + bent);
            if p < 0.30 {
                Kind::LeafyGrass
            } else if p < 0.55 {
                Kind::FineGrass
            } else if p < 0.70 {
                Kind::DryStems
            } else if p < 0.85 {
                Kind::SeedStems
            } else {
                Kind::BentGrass
            }
        }
    };
    Some(Tuft {
        xz: placed.xz,
        kind,
        scale: class.scale() * (0.8 + 0.4 * unit(h3[0])) * if reed { REED_SCALE } else { 1.0 },
        reed,
        yaw: std::f32::consts::TAU * unit(h3[1]),
        phase: unit(h3[2]),
        tint: unit(h2[2]) - 0.5,
    })
}
