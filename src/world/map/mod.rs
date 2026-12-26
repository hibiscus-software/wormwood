/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Which map the game runs on, and the definition of a map made from data.
//!
//! `slice01` is the 2 by 2 km square round Pervomaisk, read from
//! `assets/maps/slice01/` (`tools/map/gen_slice01.py` writes it).
//! `test512` is the 512 m of generated hills the game began on, kept for
//! the character and vehicle test scenes, the films and the unit tests. It
//! has no [`MapDef`]: everything that reads one takes it as an `Option`.
//!
//! The choice is `Settings::map`, overridden by `WORMWOOD_MAP`.

pub mod far;
mod offset;
mod raster;
mod roads;

use std::{
    fs,
    path::{Path, PathBuf},
};

use bevy::{asset::io::file::FileAssetReader, prelude::*};
use serde::{Deserialize, Serialize};

pub use far::FarLand;
pub use offset::world_offset;
pub use raster::{ForestDepth, LandClass, LandUse};
#[cfg(test)]
pub use roads::WHEEL_OFFSET;
pub use roads::{Road, RoadAt, RoadClass, RoadKind, RoadSurface, Roads};

use crate::world::terrain::Heightmap;

/// Chooses the map over the settings file: `slice01` or `test512`.
pub const MAP_ENV_VAR: &str = "WORMWOOD_MAP";

/// A map the game can run on. As a resource: the one it runs on.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MapChoice {
    /// The first slice: 2 by 2 km round Pervomaisk, from data.
    #[default]
    Slice01,
    /// 512 m of generated hills.
    Test512,
}

impl MapChoice {
    pub fn name(self) -> &'static str {
        match self {
            Self::Slice01 => "slice01",
            Self::Test512 => "test512",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "slice01" => Some(Self::Slice01),
            "test512" => Some(Self::Test512),
            _ => None,
        }
    }

    /// The map to load: `setting`, unless the environment names another.
    pub fn chosen(setting: Self) -> Self {
        Self::over(setting, std::env::var(MAP_ENV_VAR).ok().as_deref())
    }

    fn over(setting: Self, env: Option<&str>) -> Self {
        let Some(name) = env else {
            return setting;
        };
        Self::from_name(name).unwrap_or_else(|| {
            warn!("{MAP_ENV_VAR}={name} is not a map (slice01, test512); keeping the setting");
            setting
        })
    }
}

/// Where the player starts, world XZ. They face north (down -Z, a yaw of
/// zero), which on the first slice is towards the town. The crates that
/// used to stand round the origin stand round this.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct SpawnPoint(pub Vec2);

/// A rectangle of the map, world XZ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapRect {
    pub min: Vec2,
    pub max: Vec2,
}

impl MapRect {
    pub fn contains(&self, p: Vec2) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }
}

/// A yard: worn, level ground round a building that B6 will stand there.
#[derive(Clone, Debug, PartialEq)]
pub struct Yard {
    pub name: String,
    pub centre: Vec2,
    pub half: Vec2,
    /// Height of its ground, metres.
    pub y: f32,
}

/// A named place, with the height of the ground there.
#[derive(Clone, Debug, PartialEq)]
pub struct Poi {
    pub name: String,
    pub xz: Vec2,
    pub y: f32,
}

/// A planted shelterbelt's centre line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeltLine {
    pub from: Vec2,
    pub to: Vec2,
}

/// A map made from data: what `slice01.json` says, and the rasters the
/// ground and the plants read, decoded and kept on the CPU. Cheap to clone
/// (the rasters are shared).
#[derive(Resource, Clone, Debug)]
#[allow(
    dead_code,
    reason = "the name, fields, yards and places are for the roads and buildings to come"
)]
pub struct MapDef {
    pub name: String,
    pub seed: u32,
    /// How far the map stands from where its files say, metres: nothing
    /// but for the debug switch `WORMWOOD_WORLD_OFFSET`. Everything below
    /// is already displaced by it.
    pub offset: Vec2,
    /// The town's and the village's rectangles: B6 plants those.
    pub town: MapRect,
    pub village: MapRect,
    /// The fields round Kalynivka.
    pub fields: MapRect,
    pub yards: Vec<Yard>,
    pub pois: Vec<Poi>,
    pub shelterbelts: Vec<BeltLine>,
    /// The spawn point, with the height the data gives the ground there.
    pub spawn: Poi,
    pub land_use: LandUse,
    pub forest_depth: ForestDepth,
    /// The roads' centre lines (`roads.json`) and the raster of their
    /// surfaces.
    pub roads: Roads,
    pub road_surface: RoadSurface,
}

/// `slice01.json`, as far as the game reads it.
mod file {
    use serde::Deserialize;

    #[derive(Deserialize)]
    pub struct Map {
        pub name: String,
        pub seed: u32,
        pub origin_xz: [f32; 2],
        pub height: Height,
        pub landuse: Raster,
        pub forest_depth: Raster,
        pub road_surface: crate::world::map::roads::RoadSurfaceFile,
        pub town: Rect,
        pub village: Rect,
        pub fields: Rect,
        pub shelterbelts: Vec<Belt>,
        pub spawn: Place,
        pub yards: Vec<Yard>,
        pub pois: Vec<Poi>,
    }

    #[derive(Deserialize)]
    pub struct Height {
        pub file: String,
        pub side: usize,
        pub spacing_m: f32,
        pub min_m: f32,
        pub max_m: f32,
    }

    #[derive(Deserialize)]
    pub struct Raster {
        pub file: String,
        pub side: usize,
        pub texel_m: f32,
    }

    #[derive(Deserialize)]
    pub struct Rect {
        pub rect: [f32; 4],
    }

    #[derive(Deserialize)]
    pub struct Belt {
        pub from_xz: [f32; 2],
        pub to_xz: [f32; 2],
    }

    #[derive(Deserialize)]
    pub struct Place {
        pub x: f32,
        pub z: f32,
        pub y: f32,
    }

    #[derive(Deserialize)]
    pub struct Yard {
        pub name: String,
        pub x: f32,
        pub z: f32,
        pub half_x: f32,
        pub half_z: f32,
        pub y: f32,
    }

    #[derive(Deserialize)]
    pub struct Poi {
        pub name: String,
        pub x: f32,
        pub z: f32,
        pub y: f32,
    }
}

impl MapRect {
    /// A rectangle of the file, displaced by `offset`.
    fn placed(rect: &file::Rect, offset: Vec2) -> Self {
        let [x0, z0, x1, z1] = rect.rect;
        Self {
            min: Vec2::new(x0.min(x1), z0.min(z1)) + offset,
            max: Vec2::new(x0.max(x1), z0.max(z1)) + offset,
        }
    }
}

/// The folder of a map's files.
pub fn folder(name: &str) -> PathBuf {
    FileAssetReader::get_base_path()
        .join("assets")
        .join("maps")
        .join(name)
}

/// An 8-bit grey PNG's samples and its side. The rasters are square.
fn grey8(path: &Path, side: usize) -> Result<Vec<u8>, String> {
    let image = image::open(path).map_err(|err| format!("{}: {err}", path.display()))?;
    let image::DynamicImage::ImageLuma8(grey) = image else {
        return Err(format!("{} is not 8-bit grey", path.display()));
    };
    if grey.width() as usize != side || grey.height() as usize != side {
        return Err(format!(
            "{} is {} x {}, not {side} x {side}",
            path.display(),
            grey.width(),
            grey.height()
        ));
    }
    Ok(grey.into_raw())
}

/// An 8-bit RGB PNG's samples, three a texel, and its side.
fn rgb8(path: &Path, side: usize) -> Result<Vec<u8>, String> {
    let image = image::open(path).map_err(|err| format!("{}: {err}", path.display()))?;
    let image::DynamicImage::ImageRgb8(rgb) = image else {
        return Err(format!("{} is not 8-bit RGB", path.display()));
    };
    if rgb.width() as usize != side || rgb.height() as usize != side {
        return Err(format!(
            "{} is {} x {}, not {side} x {side}",
            path.display(),
            rgb.width(),
            rgb.height()
        ));
    }
    Ok(rgb.into_raw())
}

/// A 16-bit grey PNG's samples. Bevy's image loader is not used for it:
/// it would have to be told to keep 16 bits, and the heights are needed
/// before any asset has loaded. A file of any other depth is refused, so
/// heights are never read at 8 bits without anyone noticing.
fn grey16(path: &Path, side: usize) -> Result<Vec<u16>, String> {
    let image = image::open(path).map_err(|err| format!("{}: {err}", path.display()))?;
    let image::DynamicImage::ImageLuma16(grey) = image else {
        return Err(format!("{} is not 16-bit grey", path.display()));
    };
    if grey.width() as usize != side || grey.height() as usize != side {
        return Err(format!(
            "{} is {} x {}, not {side} x {side}",
            path.display(),
            grey.width(),
            grey.height()
        ));
    }
    Ok(grey.into_raw())
}

impl MapDef {
    /// Reads a map's definition, its heights and the rasters kept on the
    /// CPU from `assets/maps/<name>/`, displaced as the environment asks
    /// (`WORMWOOD_WORLD_OFFSET`; not at all unless it is set).
    pub fn load(name: &str) -> Result<(Self, Heightmap), String> {
        Self::load_at(name, world_offset())
    }

    /// The same, with everything the files place moved by `offset` metres.
    pub fn load_at(name: &str, offset: Vec2) -> Result<(Self, Heightmap), String> {
        let folder = folder(name);
        let json = folder.join(format!("{name}.json"));
        let text = fs::read_to_string(&json).map_err(|err| format!("{}: {err}", json.display()))?;
        let map: file::Map =
            serde_json::from_str(&text).map_err(|err| format!("{}: {err}", json.display()))?;

        // The rasters start at `origin_xz` and run `side - 1` cells from
        // there. For slice01 that is 2048 m from -1000, to +1048: the grid
        // decides, and `size_m` only repeats it.
        let origin = Vec2::from(map.origin_xz) + offset;
        let height = &map.height;
        let range = height.max_m - height.min_m;
        let heights = grey16(&folder.join(&height.file), height.side)?
            .into_iter()
            .map(|value| height.min_m + f32::from(value) / 65535.0 * range)
            .collect();
        let heightmap = Heightmap::from_samples(height.side, height.spacing_m, origin, heights);

        let land_use = LandUse::new(
            grey8(&folder.join(&map.landuse.file), map.landuse.side)?,
            map.landuse.side,
            origin,
            map.landuse.texel_m,
        )?;
        let forest_depth = ForestDepth::new(
            grey8(&folder.join(&map.forest_depth.file), map.forest_depth.side)?,
            map.forest_depth.side,
            origin,
            map.forest_depth.texel_m,
        );

        let roads = Roads::load(&folder.join("roads.json"), origin, heightmap.size(), offset)?;
        let road_surface = RoadSurface::new(
            &rgb8(&folder.join(&map.road_surface.file), map.road_surface.side)?,
            map.road_surface.side,
            origin,
            map.road_surface.texel_m,
            &roads,
        )?;

        let def = Self {
            name: map.name,
            seed: map.seed,
            offset,
            town: MapRect::placed(&map.town, offset),
            village: MapRect::placed(&map.village, offset),
            fields: MapRect::placed(&map.fields, offset),
            yards: map
                .yards
                .into_iter()
                .map(|yard| Yard {
                    name: yard.name,
                    centre: Vec2::new(yard.x, yard.z) + offset,
                    half: Vec2::new(yard.half_x, yard.half_z),
                    y: yard.y,
                })
                .collect(),
            pois: map
                .pois
                .into_iter()
                .map(|poi| Poi {
                    name: poi.name,
                    xz: Vec2::new(poi.x, poi.z) + offset,
                    y: poi.y,
                })
                .collect(),
            shelterbelts: map
                .shelterbelts
                .into_iter()
                .map(|belt| BeltLine {
                    from: Vec2::from(belt.from_xz) + offset,
                    to: Vec2::from(belt.to_xz) + offset,
                })
                .collect(),
            spawn: Poi {
                name: "spawn".to_owned(),
                xz: Vec2::new(map.spawn.x, map.spawn.z) + offset,
                y: map.spawn.y,
            },
            land_use,
            forest_depth,
            roads,
            road_surface,
        };
        Ok((def, heightmap))
    }

    /// A place given in the map's own coordinates (as its files give
    /// them), where it stands in the world.
    pub fn place(&self, xz: Vec2) -> Vec2 {
        xz + self.offset
    }

    /// Where the player starts.
    pub fn spawn_point(&self) -> SpawnPoint {
        SpawnPoint(self.spawn.xz)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::OnceLock;

    use super::*;

    /// The first slice, read once for every test that wants it.
    pub fn slice01() -> &'static (MapDef, Heightmap) {
        static MAP: OnceLock<(MapDef, Heightmap)> = OnceLock::new();
        MAP.get_or_init(|| MapDef::load("slice01").expect("slice01 loads"))
    }

    /// A place of the first slice, given as its files give it, where it
    /// stands in the world: the tests name places by the files' numbers,
    /// and `WORMWOOD_WORLD_OFFSET` may have moved the slice.
    pub fn place(x: f32, z: f32) -> Vec2 {
        slice01().0.place(Vec2::new(x, z))
    }

    #[test]
    fn the_environment_overrides_the_setting() {
        use MapChoice::*;
        assert_eq!(MapChoice::default(), Slice01);
        assert_eq!(MapChoice::over(Slice01, None), Slice01);
        assert_eq!(MapChoice::over(Slice01, Some("test512")), Test512);
        assert_eq!(MapChoice::over(Test512, Some(" Slice01 ")), Slice01);
        // A name that is no map leaves the setting alone.
        assert_eq!(MapChoice::over(Test512, Some("nowhere")), Test512);
        for map in [Slice01, Test512] {
            assert_eq!(MapChoice::from_name(map.name()), Some(map));
        }
    }

    /// The heights were decoded at 16 bits and the right way round: every
    /// named place lies at the height the generator wrote beside it.
    #[test]
    fn slice01_loads_and_its_places_are_at_their_heights() {
        let (map, heightmap) = slice01();
        assert_eq!(map.name, "slice01");
        assert_eq!(heightmap.side(), 2049);
        // 2048 cells from -1000: the square runs to +1048.
        assert_eq!(heightmap.size(), 2048.0);
        assert_eq!(heightmap.origin(), place(-1000.0, -1000.0));
        assert!(map.pois.len() >= 12 && map.yards.len() == 4 && map.shelterbelts.len() == 3);
        for poi in map.pois.iter().chain([&map.spawn]) {
            let y = heightmap.height_at(poi.xz.x, poi.xz.y);
            assert!(
                (y - poi.y).abs() < 0.02,
                "{}: {y} m, the data says {} m",
                poi.name,
                poi.y
            );
        }
        let (lowest, highest) = (0..heightmap.side())
            .flat_map(|row| (0..heightmap.side()).map(move |col| (col, row)))
            .map(|(col, row)| heightmap.sample(col, row))
            .fold((f32::MAX, f32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
        assert!((lowest + 7.44).abs() < 0.02, "lowest {lowest}");
        assert!((highest - 25.76).abs() < 0.02, "highest {highest}");
    }

    #[test]
    fn slice01_land_use_matches_the_places() {
        let (map, _) = slice01();
        let class = |x: f32, z: f32| map.land_use.class_at(place(x, z));
        // Under the bridge, in a yard, in the town.
        assert_eq!(class(300.0, -530.0), LandClass::River);
        assert_eq!(class(522.0, 392.0), LandClass::Yard);
        assert_eq!(class(300.0, -267.0), LandClass::Town);
        assert!(map.town.contains(place(300.0, -267.0)));
        assert!(!map.town.contains(map.spawn.xz));
        // Deep in a wood the depth is positive, in the river it is not.
        assert!(map.forest_depth.at(place(300.0, -530.0)) <= 0.0);
    }
}
