/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Storm cells as the cloud shaders read them (`shaders/clouds/storm.wesl`):
//! each cell's tower, anvil and rain.

use bevy::{prelude::*, render::render_resource::ShaderType};

use crate::weather::{
    WeatherState,
    precipitation::RainModel,
    storm::{
        cells::{MAX_CELLS, StormCell},
        lightning::light::{FlashLighting, MAX_GLOWS},
    },
    wind::wind_aloft,
};

/// Most storm cells drawn (`MAX_STORMS` in `shaders/clouds/types.wesl`).
pub const MAX_STORM_CLOUDS: usize = MAX_CELLS;

/// The tower's radius at the cloud base, in radii of the cell's rain.
const TOWER_RADIUS: f32 = 1.15;
/// The anvil's depth as a share of the cloud's, and at least, metres.
const ANVIL_DEPTH: f32 = 0.24;
const MIN_ANVIL_DEPTH: f32 = 900.0;
/// The rain rate a storm's trail is worked out for, mm/h.
const TRAIL_RATE: f32 = 30.0;

/// One storm cell's cloud. Field order matters (`StormCloud` in
/// `shaders/clouds/types.wesl`).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct StormCloud {
    /// The tower: its middle (XZ), its radius at the base and its top
    /// above the ground, metres.
    pub tower: Vec4,
    /// The anvil: its middle (XZ), its reach along and across the heading.
    pub anvil: Vec4,
    /// The heading (unit, XZ) and how much there is of the tower and of
    /// the anvil, 0 to 1.
    pub state: Vec4,
    /// The rain: its middle (XZ) and its extinction there, 1/m; and the
    /// anvil's depth, metres.
    pub rain: Vec4,
}

impl StormCloud {
    pub fn of(cell: &StormCell, weather: &WeatherState) -> Self {
        let layer_top = weather.cloud_top.max(weather.cloud_base + 1.0);
        let top = cell.top_now(layer_top);
        let heading = cell.heading();
        let anvil = cell.anvil_center();
        let rain = cell.rain_center();
        let rate = cell.core_rate() * cell.activity();
        Self {
            tower: cell.position.extend(cell.radius * TOWER_RADIUS).extend(top),
            anvil: anvil.extend(cell.anvil_radius()).extend(cell.anvil_width()),
            state: heading
                .extend(cell.presence())
                .extend(cell.anvil_presence()),
            rain: rain
                .extend(RainModel::for_rate(rate).extinction)
                .extend(((top - weather.cloud_base) * ANVIL_DEPTH).max(MIN_ANVIL_DEPTH)),
        }
    }
}

/// A lightning flash as the clouds see it. Field order matters
/// (`FlashGlow` in `shaders/clouds/types.wesl`).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct FlashGlow {
    /// Where (world) and its size, metres.
    pub at: Vec4,
    /// The luminance it gives at its middle, cd/m²: x to cloud, y to the
    /// rain under the clouds.
    pub light: Vec4,
}

/// The flashes lit this frame for the cloud shaders, and how many.
pub fn flash_glows(lighting: &FlashLighting) -> ([FlashGlow; MAX_GLOWS], u32) {
    let mut glows = [FlashGlow::default(); MAX_GLOWS];
    for (slot, glow) in glows.iter_mut().zip(&lighting.glows) {
        *slot = FlashGlow {
            at: glow.position.extend(glow.radius),
            light: Vec4::new(glow.cloud, glow.rain, 0.0, 0.0),
        };
    }
    (glows, lighting.glows.len().min(MAX_GLOWS) as u32)
}

/// The storm cells for the cloud shaders: each one's cloud, how many, and
/// the highest top (0 without cells).
pub fn storm_clouds(
    cells: &[StormCell],
    weather: &WeatherState,
) -> ([StormCloud; MAX_STORM_CLOUDS], u32, f32) {
    let mut clouds = [StormCloud::default(); MAX_STORM_CLOUDS];
    let mut count = 0;
    let mut top = 0.0_f32;
    for cell in cells
        .iter()
        .filter(|cell| cell.presence() > 0.0 || cell.anvil_presence() > 0.0)
        .take(MAX_STORM_CLOUDS)
    {
        let cloud = StormCloud::of(cell, weather);
        top = top.max(cloud.tower.w);
        clouds[count] = cloud;
        count += 1;
    }
    (clouds, count as u32, top)
}

/// How far a storm's rain trails behind its cloud by the ground, metres
/// (XZ): it leaves with the wind at the base and falls into slower air
/// (as `precipitation::showers::trail`).
pub fn storm_trail(weather: &WeatherState) -> Vec2 {
    let aloft = wind_aloft(weather, weather.cloud_base);
    let surface = crate::world::wind::direction_from(weather.wind_from) * weather.wind_speed;
    let fall_time = weather.cloud_base / RainModel::for_rate(TRAIL_RATE).fall_speed.max(1.0);
    (aloft - surface) * 0.5 * fall_time
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::{WeatherPreset, storm::StormCells};

    #[test]
    fn a_mature_cell_towers_over_the_layer() {
        let weather = WeatherPreset::Thunderstorm.state();
        let mut storms = StormCells::default();
        storms.place(&weather, Vec2::ZERO, (0.0, 0.0), 0.5, 1.0);
        let (clouds, count, top) = storm_clouds(&storms.cells, &weather);
        assert_eq!(count, 1);
        let cloud = clouds[0];
        assert_eq!(top, cloud.tower.w);
        assert!(top > weather.cloud_top + 2_000.0, "{top}");
        // Tower and anvil are there, the anvil wider than the tower and
        // reaching ahead of it; it rains.
        assert!(cloud.state.z > 0.99 && cloud.state.w > 0.99);
        assert!(cloud.anvil.z > 2.0 * cloud.tower.z);
        assert!((cloud.state.xy().length() - 1.0).abs() < 1e-4);
        assert!(cloud.rain.z > 1e-3 && cloud.rain.w >= MIN_ANVIL_DEPTH);
        assert_eq!(clouds[1], StormCloud::default());
    }

    #[test]
    fn no_cells_no_storm_clouds() {
        let (_, count, top) = storm_clouds(&[], &WeatherPreset::Clear.state());
        assert_eq!((count, top), (0, 0.0));
    }
}
