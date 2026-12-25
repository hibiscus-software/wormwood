/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The ground map and the puddle map on disk. Generating them for a 2 km
//! map is several noise layers over 16.8 million texels, so what was made
//! once is kept in the user's cache folder (one file a map) and read back
//! while nothing it was made from has changed.
//!
//! The file carries a key: a hash of everything the maps follow from (the
//! heights, the map's rasters, the seed) and of [`VERSION`]. A file with
//! another key is ignored and written over. **Raise `VERSION` with every
//! change to how either map is generated**, or old files go on being read.

use std::{fs, path::PathBuf};

use super::{map::GroundMap, puddles::PuddleMap};
use crate::world::{map::MapDef, terrain::heightmap::Heightmap};

/// The version of the code that generates the two maps.
pub const VERSION: u32 = 2;

/// Set to `0` to generate the maps anew and leave the cache alone, to
/// measure what generating them costs.
const ENV_VAR: &str = "WORMWOOD_GROUND_CACHE";

/// What every cache file starts with.
const MAGIC: [u8; 4] = *b"WWGM";
/// Magic, version, key, texels per side.
const HEADER: usize = 4 + 4 + 8 + 4;

/// FNV-1a over 32-bit words.
struct Hasher(u64);

impl Hasher {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn word(&mut self, word: u32) {
        self.0 = (self.0 ^ u64::from(word)).wrapping_mul(0x0000_0100_0000_01b3);
    }
}

/// The key of the maps made from these inputs by this version of the code.
pub fn key(heightmap: &Heightmap, seed: u32, map: Option<&MapDef>) -> u64 {
    let mut hasher = Hasher::new();
    hasher.word(VERSION);
    hasher.word(seed);
    hasher.word(heightmap.side() as u32);
    hasher.word(heightmap.spacing().to_bits());
    hasher.word(heightmap.origin().x.to_bits());
    hasher.word(heightmap.origin().y.to_bits());
    for height in heightmap.samples() {
        hasher.word(height.to_bits());
    }
    if let Some(map) = map {
        hasher.word(map.seed);
        for class in map.land_use.classes() {
            hasher.word(*class as u32);
        }
        for depth in map.forest_depth.values() {
            hasher.word(u32::from(*depth));
        }
        for word in map.roads.words() {
            hasher.word(word);
        }
        for [kind, edge, shoulder] in map.road_surface.texels() {
            hasher.word(u32::from_le_bytes([*kind, *edge, *shoulder, 0]));
        }
    }
    hasher.0
}

/// Whether the cache is in use.
fn enabled() -> bool {
    std::env::var(ENV_VAR).map_or(true, |value| value.trim() != "0")
}

/// The cache file of a map, in the user's cache folder.
fn file(name: &str) -> Option<PathBuf> {
    Some(
        dirs::cache_dir()?
            .join("wormwood")
            .join(format!("ground-{name}.bin")),
    )
}

/// The file's bytes for a key and the two maps.
fn encode(key: u64, ground: &GroundMap, puddles: &PuddleMap) -> Vec<u8> {
    let texels = ground.texels();
    let beds = puddles.beds();
    let side = (texels.len() as f64).sqrt() as u32;
    let mut bytes = Vec::with_capacity(HEADER + texels.len() * 4 + beds.len());
    bytes.extend(MAGIC);
    bytes.extend(VERSION.to_le_bytes());
    bytes.extend(key.to_le_bytes());
    bytes.extend(side.to_le_bytes());
    bytes.extend(texels.iter().flatten());
    bytes.extend(beds);
    bytes
}

/// The two maps out of a file's bytes, if they were made for this key and
/// this heightmap.
fn decode(bytes: &[u8], key: u64, heightmap: &Heightmap) -> Option<(GroundMap, PuddleMap)> {
    let (header, body) = bytes.split_at_checked(HEADER)?;
    let version = u32::from_le_bytes(header[4..8].try_into().ok()?);
    let stored = u64::from_le_bytes(header[8..16].try_into().ok()?);
    let side = u32::from_le_bytes(header[16..20].try_into().ok()?) as usize;
    if header[..4] != MAGIC || version != VERSION || stored != key {
        return None;
    }
    let (texels, beds) = body.split_at_checked(side * side * 4)?;
    if beds.len() != side * side {
        return None;
    }
    let texels = texels.as_chunks::<4>().0.to_vec();
    Some((
        GroundMap::from_texels(heightmap, texels)?,
        PuddleMap::from_beds(heightmap, beds.to_vec())?,
    ))
}

/// The maps kept for a map's name, if they were made for this key.
pub fn read(name: &str, key: u64, heightmap: &Heightmap) -> Option<(GroundMap, PuddleMap)> {
    if !enabled() {
        return None;
    }
    let bytes = fs::read(file(name)?).ok()?;
    decode(&bytes, key, heightmap)
}

/// Keeps the maps for next time. A failure is only logged: the game has
/// its maps either way.
pub fn write(name: &str, key: u64, ground: &GroundMap, puddles: &PuddleMap) {
    if !enabled() {
        return;
    }
    let Some(path) = file(name) else {
        return;
    };
    let result = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| {
            // Written beside it and moved into place, so a run that is
            // stopped half way leaves no broken file.
            let partial = path.with_extension("partial");
            fs::write(&partial, encode(key, ground, puddles))?;
            fs::rename(&partial, &path)
        });
    if let Err(err) = result {
        bevy::log::warn!("ground map not cached at {}: {err}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::terrain::{HillParams, ground::GROUND_SEED};

    #[test]
    fn maps_come_back_as_stored_and_only_for_their_key() {
        let heightmap = Heightmap::generate(32, 1.0, HillParams::default());
        let ground = GroundMap::generate(&heightmap, GROUND_SEED, None);
        let puddles = PuddleMap::generate(&heightmap, &ground, GROUND_SEED);
        let key = key(&heightmap, GROUND_SEED, None);
        let bytes = encode(key, &ground, &puddles);
        let (ground_back, puddles_back) = decode(&bytes, key, &heightmap).expect("decodes");
        assert_eq!(ground_back.texels(), ground.texels());
        assert_eq!(puddles_back.beds(), puddles.beds());

        // Another seed, other heights or a cut-off file: nothing.
        assert!(decode(&bytes, key + 1, &heightmap).is_none());
        assert_ne!(key, super::key(&heightmap, GROUND_SEED + 1, None));
        let other = Heightmap::generate(
            32,
            1.0,
            HillParams {
                seed: 9,
                ..HillParams::default()
            },
        );
        assert_ne!(key, super::key(&other, GROUND_SEED, None));
        assert!(decode(&bytes[..bytes.len() - 1], key, &heightmap).is_none());
        let larger = Heightmap::generate(64, 1.0, HillParams::default());
        assert!(decode(&bytes, key, &larger).is_none());
    }

    /// The first slice's key takes its rasters in.
    #[test]
    fn a_data_map_has_its_own_key() {
        let (map, heightmap) = crate::world::map::tests::slice01();
        assert_ne!(
            key(heightmap, GROUND_SEED, Some(map)),
            key(heightmap, GROUND_SEED, None)
        );
    }
}
