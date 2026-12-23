/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The window's icon: the badge of the logo kit, in the title bar and,
//! on Windows, on the taskbar. (The executable's own icon is put in by
//! `build.rs`.)
//!
//! Bevy 0.20 has no window setting for it, so once the two pictures have
//! loaded they are handed to the winit window Bevy made.

use bevy::{
    ecs::system::NonSendMarker, prelude::*, render::render_resource::TextureFormat,
    window::PrimaryWindow, winit::WINIT_WINDOWS,
};
use winit::window::Icon;

/// The badge as drawn for small sizes (the title bar) and at full detail
/// (the taskbar, Alt+Tab).
const SMALL: &str = "ui/textures/logo/badge_32.png";
const LARGE: &str = "ui/textures/logo/badge_256.png";

/// The two pictures, held until they are set.
#[derive(Resource)]
struct IconImages {
    small: Handle<Image>,
    large: Handle<Image>,
}

pub(super) fn build(app: &mut App) {
    app.add_systems(Startup, load)
        .add_systems(Update, set.run_if(resource_exists::<IconImages>));
}

fn load(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(IconImages {
        small: asset_server.load(SMALL),
        large: asset_server.load(LARGE),
    });
}

/// A picture as a winit icon: 8-bit RGBA with straight alpha.
fn icon(image: &Image) -> Option<Icon> {
    let rgba = match image.texture_descriptor.format {
        TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm => image.data.clone()?,
        _ => image.convert(TextureFormat::Rgba8UnormSrgb)?.data?,
    };
    let size = image.size();
    Icon::from_rgba(rgba, size.x, size.y).ok()
}

/// Sets the icon once both pictures are there, then is done. Winit's
/// windows may only be touched on the main thread.
fn set(
    mut commands: Commands,
    images: Res<IconImages>,
    assets: Res<Assets<Image>>,
    asset_server: Res<AssetServer>,
    window: Single<Entity, With<PrimaryWindow>>,
    _main_thread: NonSendMarker,
) {
    let failed = |handle: &Handle<Image>| asset_server.load_state(handle).is_failed();
    if failed(&images.small) || failed(&images.large) {
        warn!("window icon not set: {SMALL} or {LARGE} did not load");
        commands.remove_resource::<IconImages>();
        return;
    }
    let (Some(small), Some(large)) = (assets.get(&images.small), assets.get(&images.large)) else {
        return;
    };
    let (small, large) = (icon(small), icon(large));
    let done = WINIT_WINDOWS.with_borrow(|windows| {
        let Some(winit_window) = windows.get_window(*window) else {
            return false;
        };
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowExtWindows;
            winit_window.set_taskbar_icon(large.clone());
        }
        // Elsewhere there is one icon: the detailed one.
        winit_window.set_window_icon(if cfg!(windows) { small } else { large });
        true
    });
    if done {
        commands.remove_resource::<IconImages>();
    }
}
