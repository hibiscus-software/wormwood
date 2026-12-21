/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The bark and leaf surfaces the species files name: which textures of
//! `assets/textures/vegetation/` each takes (see `assets/textures/CREDITS.md`
//! and `docs/decisions/0017-vegetation.md`), and how they are shaded.
//!
//! Colours are linear multipliers on the scans. The art direction asks for
//! muted, cool colour, and the leaf scans are of fresh summer leaves, so
//! most are pulled towards olive.

/// A bark surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarkSet {
    /// File prefix under `textures/vegetation/` (`<prefix>_albedo` and so
    /// on), or none: the surface is the flat `colour`.
    pub textures: Option<&'static str>,
    /// Linear multiplier on the albedo (the albedo itself without
    /// textures).
    pub colour: [f32; 3],
    /// Roughness without textures.
    pub roughness: f32,
}

/// A leaf surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeafSet {
    pub textures: Option<&'static str>,
    pub colour: [f32; 3],
    pub roughness: f32,
    /// Share of the light falling on a leaf that comes out of its far
    /// side: about as much as it reflects for a fresh broad leaf, little
    /// for needles and dead stalks.
    pub translucency: f32,
}

const fn bark(textures: &'static str) -> BarkSet {
    BarkSet {
        textures: Some(textures),
        colour: [1.0, 1.0, 1.0],
        roughness: 0.9,
    }
}

pub fn bark_set(name: &str) -> Option<BarkSet> {
    Some(match name {
        "pine" => bark("bark_pine"),
        "birch" => bark("bark_birch"),
        // The scan is of a pale trunk; an old oak's is grey-brown.
        "oak" => BarkSet {
            colour: [0.6, 0.55, 0.5],
            ..bark("bark_oak")
        },
        "alder" => bark("bark_alder"),
        "aspen" => bark("bark_aspen"),
        "willow" => bark("bark_willow"),
        // Hazel's smooth grey-brown stems: the young aspen scan, browner.
        "hazel" => BarkSet {
            colour: [0.8, 0.72, 0.6],
            ..bark("bark_aspen")
        },
        // Dead reed and weed stalks: no scan yet.
        "reed" => BarkSet {
            textures: None,
            colour: [0.42, 0.35, 0.2],
            roughness: 0.6,
        },
        "weed_stalk" => BarkSet {
            textures: None,
            colour: [0.2, 0.16, 0.11],
            roughness: 0.85,
        },
        _ => return None,
    })
}

pub fn leaf_set(name: &str) -> Option<LeafSet> {
    let leaf = |textures, colour, translucency| LeafSet {
        textures: Some(textures),
        colour,
        roughness: 0.55,
        translucency,
    };
    Some(match name {
        "pine_needles" => leaf("leaf_pine", [0.8, 0.85, 0.8], 0.1),
        // Mid-October: birch has turned.
        "birch" => leaf("leaf_birch_yellow", [0.8, 0.72, 0.6], 0.45),
        "oak" => leaf("leaf_oak", [1.0, 0.8, 0.55], 0.4),
        "aspen" => leaf("leaf_aspen", [0.9, 0.8, 0.6], 0.45),
        "alder" => leaf("leaf_alder", [0.6, 0.66, 0.55], 0.4),
        "willow" => leaf("leaf_willow", [0.8, 0.8, 0.6], 0.45),
        "reed" => LeafSet {
            textures: None,
            colour: [0.45, 0.37, 0.21],
            roughness: 0.6,
            translucency: 0.2,
        },
        "weed_dry" => LeafSet {
            textures: None,
            colour: [0.17, 0.13, 0.09],
            roughness: 0.85,
            translucency: 0.05,
        },
        _ => return None,
    })
}
