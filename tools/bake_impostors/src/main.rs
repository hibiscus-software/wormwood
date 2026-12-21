/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Bakes the far level of detail of the plants: an impostor.
//!
//! From far off a tree is drawn as one upright card that turns to face the
//! viewer and shows a picture of the tree from that side. This tool makes
//! the pictures: it draws each grown plant (`tools/gen_trees`) from
//! `VIEWS` directions round its trunk with its bark scan and leaf atlas,
//! and writes them side by side as textures the game can light again:
//!
//! - `<plant>_albedo.png`: colour, before the surface's colour multiplier
//!   (the game applies it, to leaf and bark apart, so a change of season
//!   needs no new bake);
//! - `<plant>_normal.png`: the normal in the view's own axes (right, up,
//!   towards the viewer), leaf cards rounded towards the crown's shape;
//! - `<plant>_sky.png`, `_leaf.png`, `_opacity.png`: the share of the
//!   sky's light that reaches the spot (from the model's vertex colour),
//!   how much of the pixel is leaf, and how much of it is covered.
//!
//! They go to `assets/source/vegetation/impostors/`, from where
//! `compress_textures` (its `impostor_*` jobs) builds the KTX2 tiers, and
//! `assets/models/vegetation/impostors.ron` records what part of space
//! each plant's frames show. Plants below `MIN_HEIGHT` get none: they are
//! too small to see where an impostor would take over.
//!
//! Usage (from the repo root, after `gen_trees` and `compress_textures`,
//! whose plain copies of the bark and leaf textures this reads):
//!
//! ```text
//! cargo run -p bake_impostors --release                   # every plant
//! cargo run -p bake_impostors --release -- silver_birch   # one species
//! cargo run -p bake_impostors --release -- --list         # the plants, for compress.ron
//! ```

mod model;
mod raster;
mod texture;

use std::{collections::BTreeMap, fs, path::Path, process::ExitCode};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    model::Model,
    raster::{Frame, Pixels, Surface},
    texture::Texture,
};

const SPECIES_DIR: &str = "assets/models/vegetation/species";
const MODEL_DIR: &str = "assets/models/vegetation";
const SURFACES_FILE: &str = "assets/models/vegetation/surfaces.ron";
const PLAIN_DIR: &str = "assets/source/vegetation/plain";
const OUTPUT_DIR: &str = "assets/source/vegetation/impostors";
const INDEX_FILE: &str = "assets/models/vegetation/impostors.ron";

/// Views round the trunk, and how they are laid out.
const VIEWS: usize = 8;
const COLUMNS: usize = 4;
/// Edge of one view, pixels.
const FRAME: usize = 512;
/// Empty border round the plant in a frame, as a share of its size.
const MARGIN: f32 = 0.03;
/// Plants whose species file gives them less height get no impostor.
const MIN_HEIGHT: f32 = 4.5;

#[derive(Deserialize)]
struct Species {
    name: String,
    ages: Vec<Age>,
}

#[derive(Deserialize)]
struct Age {
    name: String,
    height: f32,
    variants: u32,
}

#[derive(Deserialize)]
struct Set {
    textures: Option<String>,
}

#[derive(Deserialize)]
struct Surfaces {
    bark: BTreeMap<String, Set>,
    leaf: BTreeMap<String, Set>,
}

/// What part of space a plant's frames show, metres from its foot.
#[derive(Serialize)]
struct Extent {
    half_width: f32,
    bottom: f32,
    top: f32,
}

impl Extent {
    fn of(model: &Model) -> Extent {
        let (radius, low, high) = model.extent();
        Extent {
            half_width: radius * (1.0 + 2.0 * MARGIN),
            bottom: low - MARGIN * (high - low),
            top: high + MARGIN * (high - low),
        }
    }
}

#[derive(Serialize)]
struct Index {
    views: usize,
    columns: usize,
    plants: BTreeMap<String, Extent>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

/// The plants that get an impostor: species and file stem.
fn plants() -> Result<Vec<(String, String)>, String> {
    let entries = fs::read_dir(SPECIES_DIR)
        .map_err(|e| format!("cannot read {SPECIES_DIR} (run from the repo root): {e}"))?;
    let mut paths: Vec<_> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "ron"))
        .collect();
    paths.sort();
    let mut plants = Vec::new();
    for path in paths {
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let species: Species =
            ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        for age in species.ages.iter().filter(|a| a.height >= MIN_HEIGHT) {
            for variant in 0..age.variants {
                plants.push((
                    species.name.clone(),
                    format!("{}_{}_{variant:02}", species.name, age.name),
                ));
            }
        }
    }
    Ok(plants)
}

/// The plain copy of a set's map, or white if the set has no textures.
fn load_map(set: Option<&Set>, map: &str, srgb: bool) -> Result<Texture, String> {
    match set.and_then(|s| s.textures.as_deref()) {
        None => Ok(Texture::flat([1.0; 3])),
        Some(prefix) => {
            let path = Path::new(PLAIN_DIR).join(format!("{prefix}_{map}.png"));
            Texture::load(&path, srgb)
                .map_err(|e| format!("{e} (run `cargo run -p compress_textures --release` first)"))
        }
    }
}

fn save(path: &Path, bytes: &[u8], width: usize, height: usize, grey: bool) -> Result<(), String> {
    let kind = if grey {
        image::ExtendedColorType::L8
    } else {
        image::ExtendedColorType::Rgb8
    };
    image::save_buffer(path, bytes, width as u32, height as u32, kind)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn to_byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn model_path(species: &str, stem: &str) -> std::path::PathBuf {
    Path::new(MODEL_DIR)
        .join(species)
        .join(format!("{stem}.glb"))
}

fn bake(stem: &str, species: &str, surfaces: &Surfaces) -> Result<Extent, String> {
    let model = Model::load(&model_path(species, stem))
        .map_err(|e| format!("{e} (run `cargo run -p gen_trees --release` first)"))?;
    let mut textures = Vec::new();
    for primitive in &model.primitives {
        textures.push(if primitive.leaf {
            let set = surfaces.leaf.get(&primitive.set);
            (
                load_map(set, "albedo", true)?,
                Some(load_map(set, "pack", false)?),
            )
        } else {
            (
                load_map(surfaces.bark.get(&primitive.set), "albedo", true)?,
                None,
            )
        });
    }
    let drawn: Vec<(&model::Primitive, Surface)> = model
        .primitives
        .iter()
        .zip(&textures)
        .map(|(primitive, (albedo, opacity))| {
            (
                primitive,
                Surface {
                    albedo,
                    opacity: opacity.as_ref(),
                },
            )
        })
        .collect();

    let extent = Extent::of(&model);
    let frames: Vec<Pixels> = (0..VIEWS)
        .into_par_iter()
        .map(|view| {
            let frame = Frame {
                half_width: extent.half_width,
                bottom: extent.bottom,
                top: extent.top,
                azimuth: std::f32::consts::TAU * view as f32 / VIEWS as f32,
            };
            let mut pixels = raster::draw(&drawn, frame, FRAME);
            pixels.dilate(FRAME / 8);
            pixels
        })
        .collect();

    // Lay the frames out side by side.
    let (width, height) = (COLUMNS * FRAME, VIEWS.div_ceil(COLUMNS) * FRAME);
    let mut albedo = vec![0u8; width * height * 3];
    let mut normal = vec![0u8; width * height * 3];
    let mut sky = vec![0u8; width * height];
    let mut leaf = vec![0u8; width * height];
    let mut opacity = vec![0u8; width * height];
    for (view, pixels) in frames.iter().enumerate() {
        let (ox, oy) = ((view % COLUMNS) * FRAME, (view / COLUMNS) * FRAME);
        for y in 0..FRAME {
            for x in 0..FRAME {
                let from = y * FRAME + x;
                let to = (oy + y) * width + ox + x;
                for c in 0..3 {
                    albedo[to * 3 + c] = to_byte(texture::linear_to_srgb(pixels.albedo[from][c]));
                    normal[to * 3 + c] = to_byte(0.5 + 0.5 * pixels.normal[from][c]);
                }
                sky[to] = to_byte(pixels.sky[from]);
                leaf[to] = to_byte(pixels.leaf[from]);
                opacity[to] = to_byte(pixels.cover[from]);
            }
        }
    }
    let out = Path::new(OUTPUT_DIR);
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let file = |map: &str| out.join(format!("{stem}_{map}.png"));
    save(&file("albedo"), &albedo, width, height, false)?;
    save(&file("normal"), &normal, width, height, false)?;
    save(&file("sky"), &sky, width, height, true)?;
    save(&file("leaf"), &leaf, width, height, true)?;
    save(&file("opacity"), &opacity, width, height, true)?;
    Ok(extent)
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let all = plants()?;
    if args.iter().any(|a| a == "--list") {
        for (_, stem) in &all {
            println!("                \"{stem}\",");
        }
        return Ok(());
    }
    let wanted: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    for name in &wanted {
        if !all.iter().any(|(species, _)| &species == name) {
            return Err(format!("no species named {name} with plants tall enough"));
        }
    }
    let text = fs::read_to_string(SURFACES_FILE).map_err(|e| format!("{SURFACES_FILE}: {e}"))?;
    let surfaces: Surfaces = ron::from_str(&text).map_err(|e| format!("{SURFACES_FILE}: {e}"))?;

    let mut index = Index {
        views: VIEWS,
        columns: COLUMNS,
        plants: BTreeMap::new(),
    };
    for (species, stem) in &all {
        let started = std::time::Instant::now();
        let extent = if wanted.is_empty() || wanted.contains(&species) {
            let extent = bake(stem, species, &surfaces)?;
            println!(
                "{stem:<30} {:>5.1} m wide, {:>5.1} m high, {:.1} s",
                2.0 * extent.half_width,
                extent.top - extent.bottom,
                started.elapsed().as_secs_f64()
            );
            extent
        } else {
            // Not rebaked: the index only holds what the model gives.
            Extent::of(&Model::load(&model_path(species, stem))?)
        };
        index.plants.insert(stem.clone(), extent);
    }
    let text = ron::ser::to_string_pretty(&index, ron::ser::PrettyConfig::default())
        .map_err(|e| e.to_string())?;
    fs::write(INDEX_FILE, text).map_err(|e| format!("{INDEX_FILE}: {e}"))?;
    println!("wrote {INDEX_FILE}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use glam::{Vec2, Vec3};

    use super::*;
    use crate::model::Primitive;

    /// A square card facing +Z, two metres wide, from the ground up.
    fn card(leaf: bool) -> Primitive {
        let corners = [(-1.0, 0.0), (1.0, 0.0), (1.0, 2.0), (-1.0, 2.0)];
        Primitive {
            leaf,
            set: String::new(),
            positions: corners.iter().map(|&(x, y)| Vec3::new(x, y, 0.0)).collect(),
            normals: vec![Vec3::Z; 4],
            uvs: corners
                .iter()
                .map(|&(x, y)| Vec2::new(0.5 + 0.5 * x, 0.5 * y))
                .collect(),
            sky: vec![0.5; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
        }
    }

    fn frame(azimuth: f32) -> Frame {
        Frame {
            half_width: 2.0,
            bottom: 0.0,
            top: 4.0,
            azimuth,
        }
    }

    fn drawn<'a>(
        card: &'a Primitive,
        albedo: &'a Texture,
        opacity: Option<&'a Texture>,
    ) -> [(&'a Primitive, Surface<'a>); 1] {
        [(card, Surface { albedo, opacity })]
    }

    #[test]
    fn a_card_fills_its_part_of_the_frame() {
        let (card, grey) = (card(false), Texture::flat([0.5; 3]));
        let pixels = raster::draw(&drawn(&card, &grey, None), frame(0.0), 64);
        // Half the width, the lower half of the height.
        let covered: f32 = pixels.cover.iter().sum::<f32>() / (64.0 * 64.0);
        assert!((covered - 0.25).abs() < 0.01, "covered {covered}");
        let at = |x: usize, y: usize| y * 64 + x;
        assert_eq!(pixels.cover[at(32, 8)], 0.0);
        assert_eq!(pixels.cover[at(32, 48)], 1.0);
        assert!((pixels.sky[at(32, 48)] - 0.5).abs() < 1e-3);
        assert!(pixels.normal[at(32, 48)][2] > 0.99);
    }

    #[test]
    fn a_card_seen_edge_on_covers_nothing() {
        let (card, grey) = (card(false), Texture::flat([0.5; 3]));
        let side = frame(std::f32::consts::FRAC_PI_2);
        let pixels = raster::draw(&drawn(&card, &grey, None), side, 64);
        assert!(pixels.cover.iter().sum::<f32>() < 1.0);
    }

    #[test]
    fn leaf_opacity_sets_the_cover() {
        let (card, grey) = (card(true), Texture::flat([0.5; 3]));
        let pack = Texture::flat([0.0, 0.0, 0.4]);
        let pixels = raster::draw(&drawn(&card, &grey, Some(&pack)), frame(0.0), 64);
        let covered: f32 = pixels.cover.iter().sum::<f32>() / (64.0 * 64.0);
        assert!((covered - 0.1).abs() < 0.01, "covered {covered}");
    }

    #[test]
    fn dilation_spreads_colour_but_not_cover() {
        let (card, grey) = (card(false), Texture::flat([0.5; 3]));
        let mut pixels = raster::draw(&drawn(&card, &grey, None), frame(0.0), 64);
        pixels.dilate(8);
        let at = |x: usize, y: usize| y * 64 + x;
        assert_eq!(pixels.cover[at(32, 28)], 0.0);
        assert!((pixels.albedo[at(32, 28)][0] - 0.5).abs() < 1e-3);
    }
}
