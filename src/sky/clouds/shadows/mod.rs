/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Cloud shadows.
//!
//! The sun and the moon each carry a [`DirectionalLightTexture`]:
//! a map of the clouds' transmittance along the light, which Bevy's PBR
//! lighting multiplies into the light's direct term on the terrain, the
//! grass and everything else. Bevy projects the texture orthographically
//! along the light's own axis through the light's transform, so the map is
//! placed by the light's translation (on the camera, snapped to whole
//! texels so it does not shimmer) and scale (half the map's extent). Every
//! texel is the transmittance along one line parallel to the light, which is
//! right at any height. The maps are rendered every frame before the
//! cameras (`render::shadow`), so the shadows drift with the clouds; the
//! height fog samples them too.
//!
//! The maps are [`HALF_EXTENT`] × 2 across: enough for all the terrain Bevy
//! lights (the world is under a kilometre across), at texels of a few
//! metres. Bevy's lookup can only wrap or return black outside a light
//! texture, so the maps stay tiled there; the fog, which reaches 20 km,
//! falls back to the maps' mean transmittance beyond them
//! (`shaders/sky/fog_direct.wesl`).
//!
//! The diffuse light under the clouds is `sky::ambient`'s sky under the
//! clouds, which the environment map is filtered from.

use bevy::{
    asset::RenderAssetUsages,
    light::DirectionalLightTexture,
    prelude::*,
    render::{
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_resource::{Extent3d, ShaderType, TextureDimension, TextureFormat, TextureUsages},
    },
    transform::TransformSystems,
};

use super::settings;
use crate::{
    core::CloudQuality,
    render::MainCamera,
    sky::{moon::Moon, sun::Sun},
};

/// Half the edge of each shadow map, metres: the maps cover 4 km around the
/// camera (7.8 m texels at 512, 3.9 m at 1024).
pub const HALF_EXTENT: f32 = 2_000.0;
/// Angular diameter of the sun and of the moon, radians: a cloud edge's
/// shadow is this wide per unit of distance along the light.
pub const LIGHT_ANGULAR_DIAMETER: f32 = 0.009_3;
/// Transmittance samples along each texel's line through the layer.
pub const SHADOW_STEPS: u32 = 16;
/// Format of the maps (one channel, filterable, smooth gradients).
pub const SHADOW_FORMAT: TextureFormat = TextureFormat::R16Float;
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
    /// Width of the penumbra on the ground, metres (set by the shadow pass
    /// from the cloud base).
    pub penumbra: f32,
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
            penumbra: 0.0,
            uv_from_world: uv_from_local * local_from_world,
        };
    }
    if maps.lights != placed {
        maps.lights = placed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_one_is_one() {
        assert_eq!(u16::from_le_bytes(half_one()), 0x3c00);
    }
}
