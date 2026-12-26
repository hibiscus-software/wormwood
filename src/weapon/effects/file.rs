/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The sheets as they come from files (handoff W6b): Cody's own images,
//! compressed by `tools/compress_textures` to
//! `assets/textures/weapons/effects/<name>.<tier>.ktx2` at the texture
//! quality tier. Each sheet is taken from its file if the file is there
//! and is a sheet: square, [`GRID`] whole cells a side, compressed as it
//! should be. If not, the stand-in of [`sheet`] is made in its place and
//! the log says why, once. Nothing here stops the game.
//!
//! The size of a cell is read from the file ([`Loaded`]), not assumed:
//! a tier is as wide as it is. What is in the cells was checked before
//! the sheet was compressed ([`super::grid`]).

use std::{io::Read, path::Path};

use bevy::{
    image::{ImageAddressMode, ImageFilterMode, ImageSamplerDescriptor},
    prelude::*,
};

use super::sheet::{self, GRID, Sheet};
use crate::core::tiered_textures::{load_tier, on_disk};

const FOLDER: &str = "textures/weapons/effects";

/// The relief of the marks: a normal map, cell for cell the marks'.
pub const MARK_NORMAL: &str = "WPN_FX_MARK_NORMAL";

/// What a sheet's file is called, without its tier.
pub fn name(sheet: Sheet) -> &'static str {
    match sheet {
        Sheet::Glow => "WPN_FX_GLOW",
        Sheet::Dust => "WPN_FX_DUST",
        Sheet::Mark => "WPN_FX_MARK",
    }
}

/// How a file is compressed, as its header says it (Vulkan's numbers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packed {
    /// Colour, with or without alpha (`VK_FORMAT_BC7_SRGB_BLOCK`).
    Colour = 146,
    /// Two channels of a normal (`VK_FORMAT_BC5_UNORM_BLOCK`).
    Normal = 141,
}

/// The first bytes of every KTX2 file.
const KTX2: [u8; 12] = [
    0xAB, 0x4B, 0x54, 0x58, 0x20, 0x32, 0x30, 0xBB, 0x0D, 0x0A, 0x1A, 0x0A,
];
/// As much of a file as says what it is and how large.
const HEADER: usize = 48;
/// A block of the compressed formats, texels a side.
const BLOCK: u32 = 4;

/// The side of a cell of the sheet a KTX2 file's first bytes are the
/// header of, texels: the image's side over [`GRID`].
pub fn cell_in(header: &[u8], packed: Packed) -> Result<u32, String> {
    if header.len() < HEADER || header[..12] != KTX2 {
        return Err("is not a KTX2 file".to_owned());
    }
    let word = |at: usize| {
        u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    let (format, width, height) = (word(12), word(20), word(24));
    if format != packed as u32 {
        return Err(format!("is compressed as {format}, not as {packed:?}"));
    }
    if width != height {
        return Err(format!("is {width} by {height}, not square"));
    }
    let cell = width / GRID;
    if width == 0 || !width.is_multiple_of(GRID) || !cell.is_multiple_of(BLOCK) {
        return Err(format!("has a side of {width}, not {GRID} whole cells"));
    }
    Ok(cell)
}

/// The side of a cell of the sheet in a file.
pub fn cell_of(file: &Path, packed: Packed) -> Result<u32, String> {
    let mut header = [0_u8; HEADER];
    let read = std::fs::File::open(file).and_then(|mut file| file.read_exact(&mut header));
    match read {
        Ok(()) => cell_in(&header, packed),
        Err(error) => Err(error.to_string()),
    }
    .map_err(|why| format!("{}: {why}", file.display()))
}

/// Which sheets came from their files, and the side of a cell of each.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    pub glow: Option<u32>,
    pub dust: Option<u32>,
    pub mark: Option<u32>,
    /// The marks have their relief.
    pub relief: bool,
}

impl Loaded {
    fn of(&self, sheet: Sheet) -> Option<u32> {
        match sheet {
            Sheet::Glow => self.glow,
            Sheet::Dust => self.dust,
            Sheet::Mark => self.mark,
        }
    }

    /// Whether a sheet is its file's, and not the stand-in.
    pub fn is_file(&self, sheet: Sheet) -> bool {
        self.of(sheet).is_some()
    }

    /// Texels along a side of a cell of a sheet as it is drawn.
    pub fn cell(&self, sheet: Sheet) -> u32 {
        self.of(sheet).unwrap_or(sheet::CELL)
    }

    pub fn set(&mut self, sheet: Sheet, cell: Option<u32>) {
        match sheet {
            Sheet::Glow => self.glow = cell,
            Sheet::Dust => self.dust = cell,
            Sheet::Mark => self.mark = cell,
        }
    }
}

/// A sheet is sampled inside itself, smoothly, at every size.
fn sampler() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    }
}

fn find(
    stem: &str,
    tier: &str,
    packed: Packed,
    asset_server: &AssetServer,
) -> Result<(Handle<Image>, u32), String> {
    let prefix = format!("{FOLDER}/{stem}");
    let cell = cell_of(&on_disk(&format!("{prefix}.{tier}.ktx2")), packed)?;
    let srgb = packed == Packed::Colour;
    let handle = load_tier(asset_server, &prefix, tier, srgb, sampler())
        .map_err(|file| format!("{file}: not there"))?;
    Ok((handle, cell))
}

/// A sheet at a tier: its file's, with the side of a cell of it, or the
/// stand-in and a line in the log.
pub fn load(
    sheet: Sheet,
    tier: &str,
    asset_server: &AssetServer,
    images: &mut Assets<Image>,
) -> (Handle<Image>, Option<u32>) {
    match find(name(sheet), tier, Packed::Colour, asset_server) {
        Ok((handle, cell)) => (handle, Some(cell)),
        Err(why) => {
            warn!(
                "weapon effects: {why}; the {sheet:?} sheet is the stand-in. Run \
                 compress_textures --job \"weapon_fx_*\" (see assets/models/weapons/CREDITS.md)."
            );
            (images.add(sheet::image(sheet)), None)
        }
    }
}

/// The relief of the marks at a tier, if it is there and has cells of
/// the marks' size.
pub fn relief(tier: &str, cell: u32, asset_server: &AssetServer) -> Option<Handle<Image>> {
    let found = find(MARK_NORMAL, tier, Packed::Normal, asset_server).and_then(|(handle, own)| {
        if own == cell {
            Ok(handle)
        } else {
            Err(format!(
                "{MARK_NORMAL}: cells of {own}, the marks' are {cell}"
            ))
        }
    });
    found
        .map_err(|why| warn!("weapon effects: {why}; the marks are flat."))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::tiered_textures::tier_name;

    fn header(format: u32, width: u32, height: u32) -> Vec<u8> {
        let mut header = KTX2.to_vec();
        header.extend(format.to_le_bytes());
        header.extend(1_u32.to_le_bytes());
        header.extend(width.to_le_bytes());
        header.extend(height.to_le_bytes());
        header.resize(HEADER, 0);
        header
    }

    /// The side of a cell is the file's side over eight, whatever the
    /// tier; a file that is not a sheet is refused: not KTX2, cut short,
    /// not square, not whole cells, not compressed as it should be.
    #[test]
    fn the_cell_is_read_from_the_file() {
        let colour = Packed::Colour;
        assert_eq!(cell_in(&header(146, 2048, 2048), colour), Ok(256));
        assert_eq!(cell_in(&header(146, 1024, 1024), colour), Ok(128));
        assert_eq!(cell_in(&header(146, 512, 512), colour), Ok(64));
        assert_eq!(cell_in(&header(141, 2048, 2048), Packed::Normal), Ok(256));
        let refused = |header: &[u8]| cell_in(header, colour).unwrap_err();
        assert!(refused(&header(146, 2048, 1024)).contains("not square"));
        assert!(refused(&header(146, 2044, 2044)).contains("whole cells"));
        assert!(refused(&header(146, 24, 24)).contains("whole cells"));
        assert!(refused(&header(146, 0, 0)).contains("whole cells"));
        assert!(refused(&header(145, 2048, 2048)).contains("compressed"));
        assert!(refused(&header(146, 2048, 2048)[..40]).contains("KTX2"));
        assert!(
            refused(b"\x89PNG\r\n\x1a\n and then the rest of a picture, not a sheet")
                .contains("KTX2")
        );
    }

    /// A sheet whose file is not there, or is not a sheet, is the
    /// stand-in: of the stand-in's size, and nothing stops.
    #[test]
    fn a_sheet_without_its_file_is_the_stand_in() {
        let folder = std::env::temp_dir().join(format!("wormwood-w6b-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let missing = folder.join("WPN_FX_GLOW.high.ktx2");
        let why = cell_of(&missing, Packed::Colour).unwrap_err();
        assert!(why.contains("WPN_FX_GLOW.high.ktx2"), "{why}");
        let short = folder.join("WPN_FX_DUST.high.ktx2");
        std::fs::write(&short, b"cut short").unwrap();
        assert!(cell_of(&short, Packed::Colour).is_err());
        let wide = folder.join("WPN_FX_MARK.high.ktx2");
        std::fs::write(&wide, header(146, 2048, 1024)).unwrap();
        let why = cell_of(&wide, Packed::Colour).unwrap_err();
        assert!(why.contains("not square"), "{why}");
        let whole = folder.join("WPN_FX_MARK.low.ktx2");
        std::fs::write(&whole, header(146, 512, 512)).unwrap();
        assert_eq!(cell_of(&whole, Packed::Colour), Ok(64));
        std::fs::remove_dir_all(&folder).unwrap();

        let mut loaded = Loaded::default();
        assert!(!loaded.is_file(Sheet::Dust));
        assert_eq!(loaded.cell(Sheet::Dust), sheet::CELL);
        loaded.set(Sheet::Dust, Some(256));
        assert!(loaded.is_file(Sheet::Dust) && !loaded.is_file(Sheet::Glow));
        assert_eq!(loaded.cell(Sheet::Dust), 256);
    }

    /// The sheets in the repository are sheets at every tier, and their
    /// cells are of the size the tier has. Printed for the report.
    #[test]
    fn the_sheets_in_the_repository_are_sheets() {
        use crate::core::GraphicsQuality::{High, Low, Medium, Ultra};
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(FOLDER);
        for (quality, cell) in [(Low, 64), (Medium, 128), (High, 256), (Ultra, 256)] {
            let tier = tier_name(quality);
            let files = [Sheet::Glow, Sheet::Dust, Sheet::Mark]
                .map(|sheet| (name(sheet), Packed::Colour))
                .into_iter()
                .chain([(MARK_NORMAL, Packed::Normal)]);
            for (stem, packed) in files {
                let file = folder.join(format!("{stem}.{tier}.ktx2"));
                assert_eq!(cell_of(&file, packed), Ok(cell), "{}", file.display());
                let bytes = std::fs::metadata(&file).unwrap().len();
                println!(
                    "{stem}.{tier}: {packed:?}, {} by {}, cells of {cell}, {:.2} MiB",
                    cell * GRID,
                    cell * GRID,
                    bytes as f64 / 1_048_576.0
                );
            }
        }
    }
}
