/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Game UI: menus and the in-game HUD. Style rules live in
//! `docs/ui/UI_STYLE.md` (menus) and `docs/ui/HUD_STYLE.md` (HUD).

pub mod hud;
pub mod menus;
pub mod theme;
pub mod widgets;

pub use menus::pause::PauseScreen;

use bevy::{prelude::*, window::PrimaryWindow};

pub struct GameUiPlugin;

impl Plugin for GameUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<theme::UiAssets>()
            .add_systems(Update, fit_ui_scale)
            .add_plugins((widgets::WidgetsPlugin, menus::MenusPlugin, hud::HudPlugin));
    }
}

/// All UI is laid out on a 1080-line logical canvas and scaled as a whole.
fn fit_ui_scale(window: Single<&Window, With<PrimaryWindow>>, mut scale: ResMut<UiScale>) {
    let target = (window.height() / theme::CANVAS_HEIGHT).max(0.5);
    if (scale.0 - target).abs() > f32::EPSILON {
        scale.0 = target;
    }
}
