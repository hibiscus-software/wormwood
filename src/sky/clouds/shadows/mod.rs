/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Cloud shadows and the light under the clouds.
//!
//! **Shadows.** The sun and the moon each carry a [`DirectionalLightTexture`]:
//! a map of the clouds' transmittance along the light, which Bevy's PBR
//! lighting multiplies into the light's direct term on the terrain, the
//! grass and everything else. Bevy projects the texture orthographically
//! along the light's own axis through the light's transform, so the map is
//! placed by the light's translation (on the camera, snapped to whole
//! texels so it does not shimmer) and scale (half the map's extent). Every
//! texel is the transmittance along one line parallel to the light, which is
//! right at any height. The maps are rendered every frame before the
//! cameras (`render::shadow`), so the shadows drift with the clouds; the
//! height fog samples them too. Outside the map the texture tiles, so far
//! terrain keeps (repeated) shadows instead of none.
//!
//! **Light under the clouds.** Cover takes light out of the direct beam and
//! puts part of it into diffuse light. The ground's global illuminance falls
//! by Kasten & Czeplak's `1 - 0.75 C^3.4`; the direct beam passes through
//! the gaps only (the shadow maps), so the sky's share is what remains:
//! the environment map (the atmosphere's clear-sky light) is scaled to it,
//! and the fog's sky light with it.

use bevy::{
    asset::RenderAssetUsages,
    light::{DirectionalLightTexture, GeneratedEnvironmentMapLight},
    prelude::*,
    render::{
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_resource::{Extent3d, ShaderType, TextureDimension, TextureFormat, TextureUsages},
    },
    transform::TransformSystems,
};

use super::{settings, weather::WeatherState};
use crate::{
    core::CloudQuality,
    render::MainCamera,
    sky::{
        FogState,
        celestial::SkyState,
        exposure::{clear_diffuse_share, cloudy_global_fraction},
        moon::Moon,
        sun::Sun,
    },
};

/// Half the edge of each shadow map, metres: the maps cover 24 km around the
/// camera, past which the haze hides any detail.
pub const HALF_EXTENT: f32 = 12_000.0;
/// Transmittance samples along each texel's line through the layer.
pub const SHADOW_STEPS: u32 = 16;
/// Format of the maps (one channel, filterable, smooth gradients).
pub const SHADOW_FORMAT: TextureFormat = TextureFormat::R16Float;
/// The environment light's scale stays within these bounds.
const AMBIENT_SCALE_RANGE: (f32, f32) = (0.2, 6.0);
/// Below this sine of its altitude a light casts no cloud shadow map (its
/// path through the layer would be hundreds of kilometres long).
const MIN_LIGHT_SINE: f32 = 0.02;

/// One light's shadow map as the shadow pass reads it: each texel's line
/// starts at `origin + axis_x * x + axis_y * y` (x, y in -1..1 across the
/// map) and runs towards the light. Field order matters
/// (`shaders/clouds/shadow.wesl`).
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct ShadowLight {
    pub origin: Vec3,
    /// 1 if the light casts cloud shadows this frame.
    pub enabled: u32,
    pub axis_x: Vec3,
    /// Texel size, metres.
    pub texel: f32,
    pub axis_y: Vec3,
    pub steps: u32,
    pub to_light: Vec3,
    /// World position to the map's texture coordinates, as Bevy's lighting
    /// computes them (for the fog, which samples the maps itself).
    pub uv_from_world: Mat4,
}

/// The lights that cast cloud shadows.
type SunOrMoon = Or<(With<Sun>, With<Moon>)>;

/// The sun's and the moon's cloud shadow maps (indexed 0 and 1) and where
/// they lie this frame.
#[derive(Resource, Clone, Debug, ExtractResource)]
#[extract_app(bevy::render::RenderApp)]
pub struct CloudShadowMaps {
    pub size: u32,
    pub images: [Handle<Image>; 2],
    pub lights: [ShadowLight; 2],
}

pub(in crate::sky::clouds) fn build(app: &mut App) {
    app.add_plugins(ExtractResourcePlugin::<CloudShadowMaps>::default())
        .add_systems(
            Update,
            (
                make_maps.run_if(resource_changed::<CloudQuality>),
                attach_maps,
            )
                .chain(),
        )
        .add_systems(
            Update,
            light_under_clouds
                .after(super::weather::WeatherSystems)
                .before(crate::sky::FogSystems::Apply),
        )
        .add_systems(PostUpdate, place_maps.before(TransformSystems::Propagate));
}

/// A map of the tier's size, filled with "no cloud" until it is rendered.
fn shadow_image(size: u32) -> Image {
    // 1.0 in half precision.
    let one = half_one();
    let mut image = Image::new_fill(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &one,
        SHADOW_FORMAT,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
    image
}

/// 1.0 as an IEEE half, little-endian.
fn half_one() -> [u8; 2] {
    0x3c00u16.to_le_bytes()
}

/// (Re)creates the maps at the tier's size (at startup and on a tier change).
fn make_maps(
    mut commands: Commands,
    quality: Res<CloudQuality>,
    mut images: ResMut<Assets<Image>>,
    maps: Option<Res<CloudShadowMaps>>,
) {
    let size = settings::budget(quality.0).shadow_map_size;
    if maps.is_some_and(|maps| maps.size == size) {
        return;
    }
    commands.insert_resource(CloudShadowMaps {
        size,
        images: [
            images.add(shadow_image(size)),
            images.add(shadow_image(size)),
        ],
        lights: [ShadowLight::default(); 2],
    });
}

/// Gives the sun and the moon their map (again after a tier change).
fn attach_maps(
    mut commands: Commands,
    maps: Option<Res<CloudShadowMaps>>,
    lights: Query<(Entity, Has<Sun>, Option<&DirectionalLightTexture>), SunOrMoon>,
) {
    let Some(maps) = maps else {
        return;
    };
    for (entity, is_sun, texture) in &lights {
        let image = &maps.images[usize::from(!is_sun)];
        if texture.is_none_or(|texture| texture.image != *image) {
            commands.entity(entity).insert(DirectionalLightTexture {
                image: image.clone(),
                tiled: true,
            });
        }
    }
}

/// Centres each map on the camera, snapped to its texel grid in the light's
/// frame, and records where it lies for the shadow pass and the fog.
fn place_maps(
    maps: Option<ResMut<CloudShadowMaps>>,
    camera: Option<Single<&GlobalTransform, With<MainCamera>>>,
    mut lights: Query<(&mut Transform, &DirectionalLight, Has<Sun>), SunOrMoon>,
) {
    let (Some(mut maps), Some(camera)) = (maps, camera) else {
        return;
    };
    let eye = camera.translation();
    let texel = 2.0 * HALF_EXTENT / maps.size as f32;
    let mut placed = maps.lights;
    for (mut transform, light, is_sun) in &mut lights {
        let rotation = transform.rotation;
        let local = rotation.inverse() * eye;
        let snapped = (local.xy() / texel).round() * texel;
        let translation = rotation * snapped.extend(0.0);
        let scale = Vec3::new(HALF_EXTENT, HALF_EXTENT, 1.0);
        if transform.translation != translation || transform.scale != scale {
            transform.translation = translation;
            transform.scale = scale;
        }
        // A directional light shines along its local -Z.
        let to_light = rotation * Vec3::Z;
        let local_from_world =
            Mat4::from_scale_rotation_translation(scale, rotation, translation).inverse();
        // Bevy's lookup: uv = local.xy * (-0.5, 0.5) + 0.5.
        let uv_from_local = Mat4::from_cols(
            Vec4::new(-0.5, 0.0, 0.0, 0.0),
            Vec4::new(0.0, 0.5, 0.0, 0.0),
            Vec4::new(0.0, 0.0, 1.0, 0.0),
            Vec4::new(0.5, 0.5, 0.0, 1.0),
        );
        placed[usize::from(!is_sun)] = ShadowLight {
            origin: translation,
            enabled: u32::from(light.illuminance > 0.0 && to_light.y > MIN_LIGHT_SINE),
            axis_x: rotation * Vec3::X * HALF_EXTENT,
            texel,
            axis_y: rotation * Vec3::Y * HALF_EXTENT,
            steps: SHADOW_STEPS,
            to_light,
            uv_from_world: uv_from_local * local_from_world,
        };
    }
    if maps.lights != placed {
        maps.lights = placed;
    }
}

/// Scales the sky light for the cover: the global illuminance falls to the
/// Kasten–Czeplak fraction, the direct beam to the gaps, and the sky's
/// diffuse light carries the rest.
fn light_under_clouds(
    sky: Res<SkyState>,
    weather: Res<WeatherState>,
    mut fog: ResMut<FogState>,
    mut cameras: Query<&mut GeneratedEnvironmentMapLight, With<MainCamera>>,
) {
    let scale = sky_light_scale(weather.current.cover, sky.sun_altitude);
    for mut light in &mut cameras {
        if light.intensity != scale {
            light.intensity = scale;
        }
    }
    if fog.sky_light_scale != scale {
        fog.sky_light_scale = scale;
    }
}

/// Diffuse sky light under cover `cover` relative to a clear sky, with the
/// sun at `altitude` (radians).
pub fn sky_light_scale(cover: f32, altitude: f32) -> f32 {
    let cover = cover.clamp(0.0, 1.0);
    let diffuse = clear_diffuse_share(altitude);
    // Global = direct through the gaps + diffuse; global and direct known.
    let direct = (1.0 - cover) * (1.0 - diffuse);
    ((cloudy_global_fraction(cover) - direct) / diffuse)
        .clamp(AMBIENT_SCALE_RANGE.0, AMBIENT_SCALE_RANGE.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_sky_is_unchanged() {
        for degrees in [-10.0f32, 0.0, 5.0, 30.0, 60.0] {
            let scale = sky_light_scale(0.0, degrees.to_radians());
            assert!((scale - 1.0).abs() < 1e-5, "{degrees}: {scale}");
        }
    }

    #[test]
    fn overcast_trades_direct_for_diffuse() {
        let noon = 45f32.to_radians();
        // Full overcast at a high sun: a quarter of the clear global, all
        // of it diffuse, which is more than the clear sky's own diffuse.
        let overcast = sky_light_scale(1.0, noon);
        assert!(overcast > 1.0, "{overcast}");
        // At night there is no direct beam to trade: the sky light only dims.
        let night = sky_light_scale(1.0, (-20f32).to_radians());
        assert!((night - 0.25).abs() < 1e-5, "{night}");
    }

    #[test]
    fn half_one_is_one() {
        assert_eq!(u16::from_le_bytes(half_one()), 0x3c00);
    }
}
