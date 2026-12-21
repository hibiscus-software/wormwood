/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Grows the plants of `assets/models/vegetation/` from the species files in
//! `assets/models/vegetation/species/`.
//!
//! Every species, age and variant gives one binary glTF,
//! `assets/models/vegetation/<species>/<species>_<age>_<n>.glb`, holding a
//! near and a mid mesh (bark and leaves) with wind attributes, and the
//! plant's measurements (height, trunk radius, crown bounds) for placement
//! and colliders. The same files always give the same plants. The models are
//! not committed; they are rebuilt with this tool.
//!
//! Usage (from the repo root):
//!
//! ```text
//! cargo run -p gen_trees --release                      # every species
//! cargo run -p gen_trees --release -- silver_birch      # one species
//! cargo run -p gen_trees --release -- --preview <dir>   # side views as PNG, no models
//! ```

mod canopy;
mod glb;
mod growth;
mod mesh;
mod preview;
mod rng;
mod species;

use std::{fs, path::Path, process::ExitCode};

use glam::Vec3;
use serde_json::json;

use crate::{
    glb::LodMeshes,
    growth::Skeleton,
    mesh::Lod,
    species::{Age, Species},
};

const SPECIES_DIR: &str = "assets/models/vegetation/species";
const OUTPUT_DIR: &str = "assets/models/vegetation";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// FNV-1a, so a plant's seed depends only on its names.
fn seed_of(species: &str, age: &str, variant: u32) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in species
        .bytes()
        .chain([0])
        .chain(age.bytes())
        .chain([0])
        .chain(variant.to_le_bytes())
    {
        hash = (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn load_species() -> Result<Vec<Species>, String> {
    let entries = fs::read_dir(SPECIES_DIR)
        .map_err(|e| format!("cannot read {SPECIES_DIR} (run from the repo root): {e}"))?;
    let mut paths: Vec<_> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "ron"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| {
            let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            Species::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
        })
        .collect()
}

/// Centre and half extents of the leafy crown (of the branches if bare).
fn crown_bounds(skeleton: &Skeleton) -> (Vec3, Vec3) {
    let points: Vec<Vec3> = if skeleton.leaves.is_empty() {
        skeleton
            .branches
            .iter()
            .filter(|b| b.order > 0)
            .flat_map(|b| b.points.iter().copied())
            .collect()
    } else {
        skeleton.leaves.iter().map(|l| l.base).collect()
    };
    let (min, max) = points.iter().fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(min, max), p| (min.min(*p), max.max(*p)),
    );
    if points.is_empty() {
        (Vec3::ZERO, Vec3::ZERO)
    } else {
        ((min + max) * 0.5, (max - min) * 0.5)
    }
}

fn build(species: &Species, age: &Age, variant: u32) -> (Skeleton, Vec<u8>, [usize; 2]) {
    let skeleton = growth::grow(species, age, seed_of(&species.name, &age.name, variant));
    let canopy = canopy::Canopy::new(&skeleton, species);
    let lods: Vec<LodMeshes> = [("near", Lod::NEAR), ("mid", Lod::MID)]
        .into_iter()
        .map(|(name, lod)| LodMeshes {
            name,
            wood: mesh::build_wood(&skeleton, &canopy, species.bark_size, &lod),
            leaves: mesh::build_leaves(&skeleton, &canopy, species, &lod),
        })
        .collect();
    let triangles = [0, 1].map(|i| lods[i].wood.triangles() + lods[i].leaves.triangles());
    let (centre, extent) = crown_bounds(&skeleton);
    let extras = json!({
        "species": species.name,
        "age": age.name,
        "variant": variant,
        "height": skeleton.height,
        "trunk_radius": skeleton.radius,
        "stems": species.stems,
        "crown_centre": centre.to_array(),
        "crown_extent": extent.to_array(),
        "leaves": skeleton.leaves.len(),
        "leaf_atlas": [species.leaves.atlas.0, species.leaves.atlas.1],
    });
    let bytes = glb::write(&lods, &species.bark, &species.leaf, extras);
    (skeleton, bytes, triangles)
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let preview_dir = args
        .iter()
        .position(|a| a == "--preview")
        .map(|i| {
            args.get(i + 1)
                .cloned()
                .ok_or("--preview needs a directory")
        })
        .transpose()?;
    let wanted: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--preview"))
        .map(|(_, a)| a)
        .collect();

    let all = load_species()?;
    if all.is_empty() {
        return Err(format!("no species files in {SPECIES_DIR}"));
    }
    for name in &wanted {
        if !all.iter().any(|s| &&s.name == name) {
            return Err(format!("no species named {name}"));
        }
    }

    println!(
        "{:<28} {:>7} {:>8} {:>8} {:>10} {:>10} {:>8}",
        "plant", "height", "branches", "leaves", "near tris", "mid tris", "KiB"
    );
    for species in all
        .iter()
        .filter(|s| wanted.is_empty() || wanted.contains(&&s.name))
    {
        for age in &species.ages {
            for variant in 0..age.variants {
                let (skeleton, bytes, triangles) = build(species, age, variant);
                let stem = format!("{}_{}_{variant:02}", species.name, age.name);
                println!(
                    "{:<28} {:>6.1}m {:>8} {:>8} {:>10} {:>10} {:>8}",
                    stem,
                    skeleton.height,
                    skeleton.branches.len(),
                    skeleton.leaves.len(),
                    triangles[0],
                    triangles[1],
                    bytes.len() / 1024
                );
                if let Some(dir) = &preview_dir {
                    fs::create_dir_all(dir).map_err(|e| format!("{dir}: {e}"))?;
                    let path = Path::new(dir).join(format!("{stem}.png"));
                    preview::render(&skeleton, 22.0, 640, 700)
                        .save(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))?;
                } else {
                    let dir = Path::new(OUTPUT_DIR).join(&species.name);
                    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                    let path = dir.join(format!("{stem}.glb"));
                    fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_species() -> Vec<Species> {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../",
            "assets/models/vegetation/species"
        );
        let mut paths: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "ron"))
            .collect();
        paths.sort();
        paths
            .iter()
            .map(|p| {
                Species::parse(&fs::read_to_string(p).unwrap())
                    .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
            })
            .collect()
    }

    #[test]
    fn every_species_file_parses_and_is_named_after_its_file() {
        let all = repo_species();
        assert!(all.len() >= 6, "the six trees of the handoff");
        for name in [
            "scots_pine",
            "silver_birch",
            "pedunculate_oak",
            "black_alder",
            "aspen",
            "white_willow",
        ] {
            assert!(all.iter().any(|s| s.name == name), "{name} is missing");
        }
    }

    #[test]
    fn same_names_give_the_same_bytes() {
        for species in repo_species() {
            let age = &species.ages[0];
            assert_eq!(build(&species, age, 0).1, build(&species, age, 0).1);
            if age.variants > 1 {
                assert_ne!(build(&species, age, 0).1, build(&species, age, 1).1);
            }
        }
    }

    #[test]
    fn skeletons_are_sound() {
        for species in repo_species() {
            for age in &species.ages {
                let skeleton = growth::grow(&species, age, seed_of(&species.name, &age.name, 0));
                let label = format!("{} {}", species.name, age.name);
                assert!(
                    (skeleton.height - age.height).abs() < age.height * 0.35,
                    "{label}: height {} against {}",
                    skeleton.height,
                    age.height
                );
                for (index, branch) in skeleton.branches.iter().enumerate() {
                    assert!(
                        branch.points.iter().all(|p| p.is_finite()),
                        "{label}: bad point"
                    );
                    assert!(
                        branch.points.iter().all(|p| p.y > -0.01),
                        "{label}: below ground"
                    );
                    assert!(branch.radii.iter().all(|r| *r > 0.0), "{label}: bad radius");
                    if let Some(parent) = branch.parent {
                        assert!(parent < index);
                        assert!(skeleton.branches[parent].order + 1 == branch.order);
                        assert!(branch.order <= age.depth);
                        // A branch is thinner than what it grows from.
                        let thickest = skeleton.branches[parent]
                            .radii
                            .iter()
                            .cloned()
                            .fold(0.0, f32::max);
                        assert!(
                            branch.radii[0] <= thickest,
                            "{label}: branch thicker than parent"
                        );
                        if branch.order > 1 {
                            assert_eq!(skeleton.branches[branch.primary].order, 1);
                        }
                    }
                }
                // Ranks are a permutation spread over 0 to 1.
                let mut ranks: Vec<f32> = skeleton.leaves.iter().map(|l| l.rank).collect();
                ranks.sort_by(f32::total_cmp);
                let n = ranks.len() as f32;
                for (i, rank) in ranks.iter().enumerate() {
                    assert!((rank - (i as f32 + 0.5) / n).abs() < 1e-4, "{label}: ranks");
                }
                for leaf in &skeleton.leaves {
                    assert!((leaf.along.length() - 1.0).abs() < 1e-3);
                    assert!(
                        leaf.along.dot(leaf.normal).abs() < 1e-3,
                        "{label}: leaf frame"
                    );
                }
            }
        }
    }

    #[test]
    fn meshes_are_sound_and_within_budget() {
        for species in repo_species() {
            for age in &species.ages {
                let skeleton = growth::grow(&species, age, seed_of(&species.name, &age.name, 0));
                let label = format!("{} {}", species.name, age.name);
                let canopy = canopy::Canopy::new(&skeleton, &species);
                let mut totals = [0usize; 2];
                for (slot, lod) in [Lod::NEAR, Lod::MID].iter().enumerate() {
                    for m in [
                        mesh::build_wood(&skeleton, &canopy, species.bark_size, lod),
                        mesh::build_leaves(&skeleton, &canopy, &species, lod),
                    ] {
                        let n = m.positions.len();
                        assert!(
                            m.indices.iter().all(|i| (*i as usize) < n),
                            "{label}: index"
                        );
                        assert!(
                            [
                                m.normals.len(),
                                m.tangents.len(),
                                m.uvs.len(),
                                m.wind.len(),
                                m.pivot.len(),
                                m.leaf.len()
                            ]
                            .iter()
                            .all(|l| *l == n)
                        );
                        assert!(
                            m.normals.iter().all(|v| (v.length() - 1.0).abs() < 1e-2),
                            "{label}: normal"
                        );
                        assert!(m.wind.iter().all(|w| (0.0..=1.0).contains(&w[0]) && (0.0..=2.0).contains(&w[1])));
                        totals[slot] += m.triangles();
                    }
                }
                assert!(
                    totals[0] <= 450_000,
                    "{label}: near mesh has {} triangles",
                    totals[0]
                );
                assert!(
                    totals[1] * 3 <= totals[0].max(1),
                    "{label}: mid mesh is not a third of near"
                );
            }
        }
    }

    #[test]
    fn glb_container_is_well_formed() {
        let species = &repo_species()[0];
        let bytes = build(species, &species.ages[0], 0).1;
        assert_eq!(&bytes[0..4], b"glTF");
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize,
            bytes.len()
        );
        let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        assert_eq!(&bytes[16..20], b"JSON");
        let document: serde_json::Value =
            serde_json::from_slice(&bytes[20..20 + json_len]).unwrap();
        assert_eq!(document["nodes"].as_array().unwrap().len(), 2);
        assert_eq!(&bytes[24 + json_len..28 + json_len], b"BIN\0");
        let bin_len =
            u32::from_le_bytes(bytes[20 + json_len..24 + json_len].try_into().unwrap()) as usize;
        assert_eq!(
            document["buffers"][0]["byteLength"].as_u64().unwrap() as usize,
            bin_len
        );
        for view in document["bufferViews"].as_array().unwrap() {
            let end = view["byteOffset"].as_u64().unwrap() + view["byteLength"].as_u64().unwrap();
            assert!(end as usize <= bin_len);
        }
    }
}
