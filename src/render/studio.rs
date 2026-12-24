/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The studio: a place far under the world, on a render layer of its own,
//! where a thing is lit by three lamps and a room of soft light, and drawn
//! into an image by a camera that sees nothing else. The Gear screen's item pictures and its
//! inspector are made here (`ui::gear`).
//!
//! The camera and the lamps stand still; the thing is turned in front of
//! them ([`turned`]). The view is orthographic, as the prototype's is.

use bevy::{
    asset::RenderAssetUsages,
    camera::{ImageRenderTarget, RenderTarget, ScalingMode, visibility::RenderLayers},
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    image::ImageSampler,
    light::GeneratedEnvironmentMapLight,
    prelude::*,
    render::render_resource::{
        Extent3d, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
        TextureViewDimension,
    },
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
const AMBIENT_BRIGHTNESS: f32 = 240.0;

/// The room: what a polished or metal surface has to reflect, which three
/// lamps alone do not give it (dark steel came out black with pinpoint
/// highlights). A cube map made here: dim below, brighter overhead, with
/// a soft panel where each lamp is. Luminances in cd/m²; at the camera's
/// exposure about 1,000 is white.
const ROOM_SIDE: u32 = 64;
const ROOM_FLOOR: f32 = 45.0;
const ROOM_WALL: f32 = 170.0;
const ROOM_CEILING: f32 = 420.0;
/// A panel's luminance for each lux of its lamp, and the cosine of the
/// angle from its middle at which it begins and is full.
const PANEL_PER_LUX: f32 = 0.9;
const PANEL_EDGE: (f32, f32) = (0.78, 0.93);
/// The cube map holds shares of this.
const ROOM_UNIT: f32 = 1000.0;

/// What every studio camera shares.
#[derive(Resource)]
pub struct Studio {
    room: Handle<Image>,
}

pub(super) fn build(app: &mut App) {
    app.add_systems(PreStartup, make_room);
}

fn make_room(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(Studio {
        room: images.add(room()),
    });
}

/// The light of the room from a direction, linear RGB in [`ROOM_UNIT`]s.
fn room_light(towards: Vec3) -> Vec3 {
    let up = towards.y;
    let even = if up >= 0.0 {
        ROOM_WALL + (ROOM_CEILING - ROOM_WALL) * up
    } else {
        ROOM_WALL + (ROOM_FLOOR - ROOM_WALL) * -up
    };
    let mut light = AMBIENT.to_linear().to_vec3() * even;
    for (color, lux, from) in LAMPS {
        let near = towards.dot(from.normalize());
        let share = ((near - PANEL_EDGE.0) / (PANEL_EDGE.1 - PANEL_EDGE.0)).clamp(0.0, 1.0);
        let share = share * share * (3.0 - 2.0 * share);
        light += color.to_linear().to_vec3() * lux * PANEL_PER_LUX * share;
    }
    light / ROOM_UNIT
}

/// A positive number as a 16-bit float.
fn half(value: f32) -> u16 {
    let bits = value.max(0.0).to_bits();
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    if exponent <= 0 {
        0
    } else if exponent >= 31 {
        0x7bff
    } else {
        ((exponent as u16) << 10) | ((bits >> 13) & 0x3ff) as u16
    }
}

/// The room as a cube map: +X, -X, +Y, -Y, +Z, -Z.
fn room() -> Image {
    let mut data = Vec::with_capacity((ROOM_SIDE * ROOM_SIDE * 6 * 8) as usize);
    for face in 0..6 {
        for row in 0..ROOM_SIDE {
            for column in 0..ROOM_SIDE {
                let u = (column as f32 + 0.5) / ROOM_SIDE as f32 * 2.0 - 1.0;
                let v = (row as f32 + 0.5) / ROOM_SIDE as f32 * 2.0 - 1.0;
                let towards = match face {
                    0 => Vec3::new(1.0, -v, -u),
                    1 => Vec3::new(-1.0, -v, u),
                    2 => Vec3::new(u, 1.0, v),
                    3 => Vec3::new(u, -1.0, -v),
                    4 => Vec3::new(u, -v, 1.0),
                    _ => Vec3::new(-u, -v, -1.0),
                };
                let light = room_light(towards.normalize());
                for channel in [light.x, light.y, light.z, 1.0] {
                    data.extend_from_slice(&half(channel).to_le_bytes());
                }
            }
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: ROOM_SIDE,
            height: ROOM_SIDE,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    image
}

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
pub fn camera(
    studio: &Studio,
    index: u8,
    target: Handle<Image>,
    width: f32,
    height: f32,
) -> impl Bundle {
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
        GeneratedEnvironmentMapLight {
            environment_map: studio.room.clone(),
            intensity: ROOM_UNIT,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_are_what_they_say() {
        assert_eq!(half(0.0), 0);
        assert_eq!(half(1.0), 0x3c00);
        assert_eq!(half(0.5), 0x3800);
        assert_eq!(half(2.5), 0x4100);
    }

    /// The room is a whole cube map, brightest where the key lamp is and
    /// never brighter than a lamp's own white.
    #[test]
    fn the_room_is_soft() {
        let image = room();
        let data = image.data.as_ref().unwrap();
        assert_eq!(data.len(), (ROOM_SIDE * ROOM_SIDE * 6 * 8) as usize);
        let key = room_light(LAMPS[0].2.normalize());
        let floor = room_light(Vec3::NEG_Y);
        let ahead = room_light(Vec3::Z);
        assert!(key.x > 2.0 && key.x < 3.0, "{key}");
        assert!(floor.x < 0.06, "{floor}");
        assert!(ahead.x > 0.1 && ahead.x < 0.3, "{ahead}");
    }
}
