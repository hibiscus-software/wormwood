/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Cover: a top-down depth of everything that keeps the rain off, so rain
//! stops under roofs and tree crowns.
//!
//! An orthographic camera looks straight down on a square around the main
//! camera and draws only what carries [`RainCover`] (render layer
//! [`COVER_LAYER`]; the terrain is not in it, the scene's own depth hides
//! rain behind the ground). Its depth buffer is the map: the rain shaders
//! read it in the same frame and drop every streak and splash below the
//! highest cover over it (`cover_height` in `shaders/weather/rain_frame.wesl`).
//!
//! The camera only runs while it rains. It is on its own render layer, so
//! the lights (layer 0) cast no shadow maps for it. It moves in whole
//! texels, so the map does not shimmer as the main camera moves.
//!
//! Anything that should stop rain gets [`RainCover`] on the entity that
//! holds its mesh: stage 08 trees, stage 10 characters, later buildings.

use bevy::{
    camera::{
        Camera3dDepthTextureUsage, RenderTarget, ScalingMode,
        visibility::{RenderLayers, VisibilitySystems},
    },
    core_pipeline::tonemapping::Tonemapping,
    prelude::*,
    render::{
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_resource::{TextureFormat, TextureUsages},
        view::DebandDither,
    },
    transform::TransformSystems,
};

use super::{Rain, intensity::TRACE_RATE};
use crate::{core::WeatherQuality, render::MainCamera};

/// The render layer of things that stop rain (besides the default layer).
pub const COVER_LAYER: usize = 7;
/// Edge of the square the map covers, metres: the far box of streaks and
/// the splashes around it.
pub const COVER_METRES: f32 = 64.0;
/// How far above the main camera the cover camera sits, and how far down it
/// sees, metres.
const COVER_ABOVE: f32 = 40.0;
const COVER_RANGE: f32 = 100.0;

/// Stops rain: put it on an entity with a mesh (a roof, a tree crown).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct RainCover;

/// The cover camera.
#[derive(Component, Clone, Copy, Debug, Default, ExtractComponent)]
#[extract_app(bevy::render::RenderApp)]
pub struct RainCoverView;

/// Where the cover map lies this frame.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct CoverRegion {
    /// World XZ of the map's (0, 0) corner.
    pub origin: Vec2,
    /// Edge of the map, metres.
    pub size: f32,
    /// World height of the cover camera.
    pub top: f32,
    /// Depth range of the camera, metres; 0 while there is no map.
    pub range: f32,
}

/// Places the cover camera (`PostUpdate`); read [`CoverRegion`] after it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CoverSystems;

pub(super) fn build(app: &mut App) {
    app.init_resource::<CoverRegion>()
        .add_plugins(ExtractComponentPlugin::<RainCoverView>::default())
        .add_observer(mark_cover)
        .add_systems(Startup, spawn_camera)
        .add_systems(
            Update,
            resize.run_if(
                resource_changed::<WeatherQuality>.and_then(not(resource_added::<WeatherQuality>)),
            ),
        )
        .add_systems(
            PostUpdate,
            follow
                .in_set(CoverSystems)
                .after(TransformSystems::Propagate)
                .before(VisibilitySystems::UpdateFrusta),
        );
}

/// Cover is drawn by the cover camera too, besides whatever draws it
/// already (the main camera, unless it is on other layers of its own).
fn mark_cover(add: On<Add<RainCover>>, mut commands: Commands, layers: Query<&RenderLayers>) {
    let drawn = layers.get(add.entity).cloned().unwrap_or_default();
    commands.entity(add.entity).insert(drawn.with(COVER_LAYER));
}

/// The image the cover camera renders its (unused) colour into; the map is
/// its depth buffer, which has the same size.
fn target(size: u32, images: &mut Assets<Image>) -> Handle<Image> {
    images.add(Image::new_target_texture(
        size,
        size,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ))
}

fn spawn_camera(
    mut commands: Commands,
    quality: Res<WeatherQuality>,
    mut images: ResMut<Assets<Image>>,
) {
    let _span = crate::core::profile::span("weather::precipitation::occlusion::spawn_camera");
    let size = quality.budget().rain_cover_size;
    commands.spawn((
        RainCoverView,
        Name::new("Rain cover camera"),
        Camera3d {
            depth_texture_usages: Camera3dDepthTextureUsage::from(
                TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            ),
            ..default()
        },
        Camera {
            // Before the main camera, which reads this one's depth.
            order: -1,
            is_active: false,
            ..default()
        },
        RenderTarget::Image(target(size, &mut images).into()),
        Projection::Orthographic(OrthographicProjection {
            near: 0.0,
            far: COVER_RANGE,
            scaling_mode: ScalingMode::Fixed {
                width: COVER_METRES,
                height: COVER_METRES,
            },
            ..OrthographicProjection::default_3d()
        }),
        RenderLayers::layer(COVER_LAYER),
        Msaa::Off,
        Tonemapping::None,
        DebandDither::Disabled,
        // Straight down, north (-Z) up: the map's U runs east, its V south.
        Transform::from_xyz(0.0, COVER_ABOVE, 0.0).looking_to(Vec3::NEG_Y, Vec3::NEG_Z),
    ));
}

/// A new tier: a map of that tier's size.
fn resize(
    mut commands: Commands,
    quality: Res<WeatherQuality>,
    mut images: ResMut<Assets<Image>>,
    camera: Single<Entity, With<RainCoverView>>,
) {
    let size = quality.budget().rain_cover_size;
    commands
        .entity(*camera)
        .insert(RenderTarget::Image(target(size, &mut images).into()));
}

/// Keeps the cover camera over the main camera, in whole texels, and runs
/// it only while it rains.
fn follow(
    rain: Res<Rain>,
    quality: Res<WeatherQuality>,
    main: Query<&GlobalTransform, (With<MainCamera>, Without<RainCoverView>)>,
    cover: Single<(&mut Camera, &mut Transform, &mut GlobalTransform), With<RainCoverView>>,
    mut region: ResMut<CoverRegion>,
) {
    let (mut camera, mut transform, mut global) = cover.into_inner();
    let raining = rain.rate > TRACE_RATE;
    let Some(eye) = main.single().ok().filter(|_| raining) else {
        if camera.is_active {
            camera.is_active = false;
        }
        region.set_if_neq(CoverRegion::default());
        return;
    };
    if !camera.is_active {
        camera.is_active = true;
    }
    let eye = eye.translation();
    let texel = COVER_METRES / quality.budget().rain_cover_size as f32;
    let centre = (eye.xz() / texel).round() * texel;
    let top = (eye.y + COVER_ABOVE).ceil();
    let translation = Vec3::new(centre.x, top, centre.y);
    if transform.translation != translation {
        transform.translation = translation;
        // Transforms were propagated before this system.
        *global = GlobalTransform::from(*transform);
    }
    region.set_if_neq(CoverRegion {
        origin: centre - Vec2::splat(0.5 * COVER_METRES),
        size: COVER_METRES,
        top,
        range: COVER_RANGE,
    });
}
