/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Game UI: menus and the in-game HUD, as `docs/ui/WORMWOOD_UI_V3.md`
//! sets them out.

pub mod gear;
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
            .add_plugins((
                widgets::WidgetsPlugin,
                menus::MenusPlugin,
                hud::HudPlugin,
                gear::GearPlugin,
            ));
    }
}

/// All UI is laid out on a 1080-line logical canvas and scaled as a whole,
/// but never so small that its secondary text falls under 12 pixels: a
/// window shorter than that floor allows keeps the type and loses margin.
pub(crate) fn fit_ui_scale(
    window: Single<&Window, With<PrimaryWindow>>,
    mut scale: ResMut<UiScale>,
) {
    let target = (window.height() / theme::CANVAS_HEIGHT).max(theme::metric::MIN_UI_SCALE);
    if (scale.0 - target).abs() > f32::EPSILON {
        scale.0 = target;
    }
}
