/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Render scale. Below 1 the [`MainCamera`] draws the 3D view, post-
//! processing included, into an image that share of the window's size; a
//! second camera shows it stretched across the window (bilinear), and the
//! UI draws on that camera at full resolution.
//!
//! Bevy 0.20's `MainPassResolutionOverride` only shrinks the main pass for
//! an upscaler such as DLSS, so a plain scaled target is used instead.

use bevy::{
    camera::{ImageRenderTarget, RenderTarget},
    image::ImageSampler,
    prelude::*,
    render::render_resource::TextureFormat,
    window::{PrimaryWindow, WindowRef},
};

use super::MainCamera;
use crate::core::Settings;

/// The lowest render scale the settings allow.
pub const MIN_RENDER_SCALE: f32 = 0.5;

pub(super) fn build(app: &mut App) {
    app.add_systems(PostUpdate, follow_render_scale);
}

/// The image the main camera draws into while scaled.
#[derive(Resource)]
struct ScaledTarget(Handle<Image>);

/// The camera that shows the scaled image (and carries the UI).
#[derive(Component)]
struct Presenter;

/// The full-window UI node that shows the scaled image.
#[derive(Component)]
struct ScaledView;

fn target_image(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    image.sampler = ImageSampler::linear();
    image
}

/// Size of the scaled image for a window, or `None` at full scale.
fn scaled_size(window: UVec2, scale: f32) -> Option<UVec2> {
    let scale = scale.clamp(MIN_RENDER_SCALE, 1.0);
    if scale > 0.999 || window.min_element() == 0 {
        return None;
    }
    Some(
        (window.as_vec2() * scale)
            .round()
            .as_uvec2()
            .max(UVec2::ONE),
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "owns the scaled target's setup and teardown"
)]
fn follow_render_scale(
    mut commands: Commands,
    settings: Res<Settings>,
    window: Single<&Window, With<PrimaryWindow>>,
    cameras: Query<(Entity, Option<&RenderTarget>), With<MainCamera>>,
    target: Option<Res<ScaledTarget>>,
    mut images: ResMut<Assets<Image>>,
    presenters: Query<Entity, With<Presenter>>,
    views: Query<Entity, With<ScaledView>>,
) {
    let ours = |render_target: Option<&RenderTarget>| {
        matches!((render_target, &target),
            (Some(RenderTarget::Image(image)), Some(target)) if image.handle == target.0)
    };
    let on_window = |render_target: Option<&RenderTarget>| {
        matches!(
            render_target,
            None | Some(RenderTarget::Window(WindowRef::Primary))
        )
    };

    let Some(size) = scaled_size(window.physical_size(), settings.graphics.render_scale) else {
        if target.is_some() {
            for (camera, render_target) in &cameras {
                if ours(render_target) {
                    commands
                        .entity(camera)
                        .insert(RenderTarget::Window(WindowRef::Primary));
                }
            }
            for entity in presenters.iter().chain(&views) {
                commands.entity(entity).despawn();
            }
            commands.remove_resource::<ScaledTarget>();
        }
        return;
    };

    let handle = match &target {
        Some(target) => {
            if let Some(image) = images.get(&target.0)
                && image.size() != size
            {
                // Same handle, new texture: the camera and the view follow.
                let _ = images.insert(&target.0, target_image(size));
            }
            target.0.clone()
        }
        None => {
            let handle = images.add(target_image(size));
            commands.spawn((
                Presenter,
                Name::new("Render scale presenter"),
                Camera2d,
                Camera {
                    order: 1,
                    clear_color: ClearColorConfig::Custom(Color::BLACK),
                    ..default()
                },
            ));
            commands.spawn((
                ScaledView,
                Name::new("Scaled view"),
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                ImageNode::new(handle.clone()),
                GlobalZIndex(i32::MIN),
                Pickable::IGNORE,
            ));
            commands.insert_resource(ScaledTarget(handle.clone()));
            handle
        }
    };
    // Leave other image targets (offscreen captures) alone.
    for (camera, render_target) in &cameras {
        if on_window(render_target) {
            commands
                .entity(camera)
                .insert(RenderTarget::Image(ImageRenderTarget {
                    handle: handle.clone(),
                    scale_factor: 1.0,
                }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_scale_needs_no_target() {
        assert_eq!(scaled_size(UVec2::new(2560, 1440), 1.0), None);
        assert_eq!(scaled_size(UVec2::ZERO, 0.5), None);
        assert_eq!(
            scaled_size(UVec2::new(2560, 1440), 0.75),
            Some(UVec2::new(1920, 1080))
        );
        assert_eq!(
            scaled_size(UVec2::new(2560, 1440), 0.1),
            Some(UVec2::new(1280, 720))
        );
    }
}
