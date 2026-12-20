/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Stars: a per-tier BC6H KTX2 baked by `tools/compress_textures` from the
//! Yale Bright Star Catalogue (every naked-eye star at its catalogue flux and
//! colour) over the NASA SVS Milky Way 2020 map (Gaia faint stars), or a
//! procedural, magnitude-calibrated starfield when the map is missing. Both are drawn in physical units by the celestial
//! background and turn with sidereal time through the equatorial frame, so
//! the atmosphere's inscattered light hides them in daylight, in twilight and
//! under a bright moon, and its transmittance dims them near the horizon.

use bevy::prelude::*;
use serde::Deserialize;

use super::celestial::{
    background::{FLAG_STAR_TEXTURE, SkyMaterial, SkyMaterialHandle},
    textures::{load_tier, on_disk, tier_name},
};
use crate::core::GraphicsQuality;

const MAP_PREFIX: &str = "textures/sky/stars";
/// Written by the bake: the map's storage scale (radiance × 100).
const CALIBRATION: &str = "textures/sky/stars.calibration.ron";

/// Photometric calibration of the star map.
#[derive(Deserialize, Debug)]
struct Calibration {
    /// Radiance in cd/m² per unit of map luminance.
    candela_per_unit: f64,
    /// Fitted slope of log flux against log illuminance; 1 if flux-linear.
    slope: f64,
}

/// Beyond this, map brightness is not proportional to stellar flux and the
/// linear scale is only approximate.
const SLOPE_TOLERANCE: f64 = 0.1;

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Update,
        select_map.run_if(resource_changed::<GraphicsQuality>),
    );
}

/// Picks the tier's star map if it and its calibration exist; otherwise the
/// shader draws procedural stars.
fn select_map(
    quality: Res<GraphicsQuality>,
    asset_server: Res<AssetServer>,
    sky: Res<SkyMaterialHandle>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let map = load_tier(&asset_server, MAP_PREFIX, tier_name(*quality), false)
        .and_then(|handle| read_calibration().map(|scale| (handle, scale)));
    let Some(mut material) = materials.get_mut(&sky.0) else {
        return;
    };
    match map {
        Ok((handle, scale)) => {
            material.stars = Some(handle);
            material.params.star_map_scale = scale;
            material.params.flags |= FLAG_STAR_TEXTURE;
        }
        Err(missing) => {
            warn!(
                "star map {missing} not found; drawing procedural stars. Fetch and \
                 compress the NASA Deep Star Maps (see assets/textures/CREDITS.md)."
            );
            material.stars = None;
            material.params.flags &= !FLAG_STAR_TEXTURE;
        }
    }
}

fn read_calibration() -> Result<f32, String> {
    let file = on_disk(CALIBRATION);
    let text = std::fs::read_to_string(&file).map_err(|_| file.display().to_string())?;
    let calibration: Calibration = ron::from_str(&text).map_err(|error| {
        error!("{}: {error}", file.display());
        file.display().to_string()
    })?;
    if (calibration.slope - 1.0).abs() >= SLOPE_TOLERANCE {
        warn!(
            "star map is not flux-linear (slope {:.3}); star brightness is approximate",
            calibration.slope
        );
    }
    Ok(calibration.candela_per_unit as f32)
}
