/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The studio: a place far under the world, on a render layer of its own,
//! where a thing is lit by three lamps and drawn into an image by a camera
//! that sees nothing else. The Gear screen's item pictures and its
//! inspector are made here (`ui::gear`).
//!
//! The camera and the lamps stand still; the thing is turned in front of
//! them ([`turned`]). The view is orthographic, as the prototype's is.

use bevy::{
    camera::{ImageRenderTarget, RenderTarget, ScalingMode, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    image::ImageSampler,
    prelude::*,
    render::render_resource::TextureFormat,
};

/// The layer of everything in the studio.
pub const STUDIO_LAYER: usize = 8;
/// Where the studio's first stand is; others are set apart from it.
const STUDIO_AT: Vec3 = Vec3::new(0.0, -4000.0, 0.0);
/// Metres between stands.
const STAND_GAP: f32 = 50.0;
/// How far the camera stands from the thing.
const CAMERA_BACK: f32 = 10.0;

/// The lamps: colour, illuminance (lux) and where each shines from. A
/// warm key from the upper left, a cool fill from the right and a rim
/// from behind, over a soft ambient: the prototype viewer's set. At the
/// camera's default exposure about 3,100 lux on a white surface is white,
/// so the key alone leaves white cloth with its folds showing.
const LAMPS: [(Color, f32, Vec3); 3] = [
    (
        Color::srgb(1.0, 0.957, 0.871),
        2250.0,
        Vec3::new(-3.5, 5.0, 3.5),
    ),
    (
        Color::srgb(0.89, 0.93, 1.0),
        850.0,
        Vec3::new(4.0, 1.0, 3.0),
    ),
    (
        Color::srgb(1.0, 0.969, 0.863),
        2600.0,
        Vec3::new(2.0, 3.0, -4.0),
    ),
];
const AMBIENT: Color = Color::srgb(0.93, 0.95, 1.0);
const AMBIENT_BRIGHTNESS: f32 = 420.0;

pub fn layers() -> RenderLayers {
    RenderLayers::layer(STUDIO_LAYER)
}

/// The middle of a stand.
pub fn stand(index: u8) -> Vec3 {
    STUDIO_AT + Vec3::X * STAND_GAP * f32::from(index)
}

/// An image a studio camera can draw into, see-through where nothing is.
pub fn picture(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(
        size.x.max(1),
        size.y.max(1),
        TextureFormat::Rgba8UnormSrgb,
        None,
    );
    image.sampler = ImageSampler::linear();
    image
}

/// Where a thing whose middle is `centre` (in its own space) goes on a
/// stand, turned by `rotation`.
pub fn turned(index: u8, centre: Vec3, rotation: Quat) -> Transform {
    Transform {
        translation: stand(index) - rotation * centre,
        rotation,
        scale: Vec3::ONE,
    }
}

/// A camera that draws the stand into `target`, `width` by `height`
/// metres of it.
pub fn camera(index: u8, target: Handle<Image>, width: f32, height: f32) -> impl Bundle {
    (
        Camera3d::default(),
        Camera {
            // Before the main camera, so the picture is there to be shown.
            order: -10 - isize::from(index),
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::Image(ImageRenderTarget {
            handle: target,
            scale_factor: 1.0,
        }),
        projection(width, height),
        Transform::from_translation(stand(index) + Vec3::Z * CAMERA_BACK)
            .looking_at(stand(index), Vec3::Y),
        Tonemapping::None,
        DebandDither::Disabled,
        Msaa::Sample4,
        layers(),
        AmbientLight {
            color: AMBIENT,
            brightness: AMBIENT_BRIGHTNESS,
            ..default()
        },
    )
}

/// The view of a studio camera.
pub fn projection(width: f32, height: f32) -> Projection {
    Projection::Orthographic(OrthographicProjection {
        scaling_mode: ScalingMode::Fixed { width, height },
        near: 0.01,
        far: CAMERA_BACK * 2.0,
        ..OrthographicProjection::default_3d()
    })
}

/// The studio's lamps. They light only what is on the studio's layer.
pub fn lamps() -> [impl Bundle; 3] {
    LAMPS.map(|(color, illuminance, from)| {
        (
            DirectionalLight {
                color,
                illuminance,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(from).looking_at(Vec3::ZERO, Vec3::Y),
            layers(),
        )
    })
}
