/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Palette, metrics and asset handles. Keep in sync with `docs/ui/UI_STYLE.md`,
//! `docs/ui/HUD_STYLE.md`, `tools/ui/preview_menus.py` and
//! `tools/ui/preview_hud.py`.

use bevy::prelude::*;

/// Logical canvas height every size below is expressed against.
pub const CANVAS_HEIGHT: f32 = 1080.0;
/// Textures are authored at 2x, so a tile is drawn at half its pixel size.
pub const TEXTURE_SCALE: f32 = 0.5;

pub mod color {
    use bevy::prelude::*;

    pub const VOID: Color = Color::srgb_u8(0x08, 0x09, 0x0A);
    pub const GUNMETAL_900: Color = Color::srgb_u8(0x15, 0x18, 0x1A);
    pub const GUNMETAL_800: Color = Color::srgb_u8(0x1E, 0x22, 0x24);
    pub const GUNMETAL_700: Color = Color::srgb_u8(0x2B, 0x30, 0x33);
    pub const GUNMETAL_600: Color = Color::srgb_u8(0x3D, 0x44, 0x47);
    pub const GUNMETAL_500: Color = Color::srgb_u8(0x58, 0x60, 0x64);
    pub const STEEL: Color = Color::srgb_u8(0x8E, 0x96, 0x99);
    pub const BONE: Color = Color::srgb_u8(0xD4, 0xD2, 0xC8);
    pub const HOT: Color = Color::srgb_u8(0xF2, 0xF0, 0xE8);
    pub const AMBER: Color = Color::srgb_u8(0xC9, 0xA2, 0x4A);
    pub const RED: Color = Color::srgb_u8(0xB5, 0x52, 0x3C);
}

pub mod metric {
    pub const HAIRLINE: f32 = 1.0;
    pub const PAD: f32 = 12.0;
    pub const GAP: f32 = 6.0;
    pub const TAB_HEIGHT: f32 = 24.0;
    pub const BUTTON_HEIGHT: f32 = 32.0;
    pub const ACTION_HEIGHT: f32 = 28.0;
    pub const ACTION_WIDTH: f32 = 96.0;
    pub const TAB_BAR_HEIGHT: f32 = 32.0;
    pub const TAB_WIDTH: f32 = 120.0;
    pub const FOOTER_HEIGHT: f32 = 44.0;
    pub const TEXT_TAB: f32 = 13.0;
    pub const TEXT_BUTTON: f32 = 14.0;
    pub const TEXT_ACTION: f32 = 13.0;
    pub const TEXT_HINT: f32 = 11.0;
    pub const TEXT_KEYCAP: f32 = 10.0;
    /// Gap between a HUD element and the screen edge.
    pub const HUD_MARGIN: f32 = 16.0;
    /// Fill opacity for HUD panels: a tint, not a backing.
    pub const HUD_FILL_ALPHA: f32 = 0.20;
    /// Opacity of HUD hairlines (`STEEL`).
    pub const HUD_LINE_ALPHA: f32 = 0.6;
    /// Opacity and offset of the drop shadow under HUD text and ticks (`VOID`).
    pub const HUD_SHADOW_ALPHA: f32 = 0.75;
    pub const HUD_SHADOW_OFFSET: f32 = 1.0;
    /// Opacity of HUD items that are present but inactive or empty.
    pub const HUD_DIM_ALPHA: f32 = 0.45;
    /// A level at or below these fractions turns amber, then red.
    pub const HUD_LOW: f32 = 0.25;
    pub const HUD_CRITICAL: f32 = 0.10;
}

#[derive(Resource)]
pub struct UiAssets {
    pub font_semibold: Handle<Font>,
    pub font_regular: Handle<Font>,
    pub noise_fine: Handle<Image>,
    pub sheen_v: Handle<Image>,
    pub chevron_right: Handle<Image>,
    pub vignette: Handle<Image>,
    pub grain: Handle<Image>,
    pub caret_down: Handle<Image>,
    pub weather_clear: Handle<Image>,
    pub weather_overcast: Handle<Image>,
    pub weather_fog: Handle<Image>,
    pub weather_rain: Handle<Image>,
    pub weather_storm: Handle<Image>,
    pub weather_snow: Handle<Image>,
    pub grenade_frag: Handle<Image>,
    pub grenade_smoke: Handle<Image>,
    pub player_arrow: Handle<Image>,
    pub view_cone: Handle<Image>,
}

impl FromWorld for UiAssets {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        Self {
            font_semibold: assets.load("ui/fonts/RobotoCondensed-SemiBold.ttf"),
            font_regular: assets.load("ui/fonts/RobotoCondensed-Regular.ttf"),
            noise_fine: assets.load("ui/textures/surfaces/noise_fine.png"),
            sheen_v: assets.load("ui/textures/surfaces/sheen_v.png"),
            chevron_right: assets.load("ui/textures/decals/chevron_right.png"),
            vignette: assets.load("ui/textures/overlays/vignette.png"),
            grain: assets.load("ui/textures/overlays/grain.png"),
            caret_down: assets.load("ui/textures/decals/caret_down.png"),
            weather_clear: assets.load("ui/textures/icons/weather_clear.png"),
            weather_overcast: assets.load("ui/textures/icons/weather_overcast.png"),
            weather_fog: assets.load("ui/textures/icons/weather_fog.png"),
            weather_rain: assets.load("ui/textures/icons/weather_rain.png"),
            weather_storm: assets.load("ui/textures/icons/weather_storm.png"),
            weather_snow: assets.load("ui/textures/icons/weather_snow.png"),
            grenade_frag: assets.load("ui/textures/icons/grenade_frag.png"),
            grenade_smoke: assets.load("ui/textures/icons/grenade_smoke.png"),
            player_arrow: assets.load("ui/textures/decals/player_arrow.png"),
            view_cone: assets.load("ui/textures/decals/view_cone.png"),
        }
    }
}

impl UiAssets {
    pub fn semibold(&self, size: f32) -> TextFont {
        TextFont {
            font: self.font_semibold.clone().into(),
            font_size: FontSize::Px(size),
            ..default()
        }
    }

    pub fn regular(&self, size: f32) -> TextFont {
        TextFont {
            font: self.font_regular.clone().into(),
            font_size: FontSize::Px(size),
            ..default()
        }
    }
}

/// Drop shadow that keeps HUD text readable over any part of the world.
pub fn hud_shadow() -> TextShadow {
    TextShadow {
        offset: Vec2::splat(metric::HUD_SHADOW_OFFSET),
        color: color::VOID.with_alpha(metric::HUD_SHADOW_ALPHA),
    }
}

/// [`hud_shadow`] faded to match text drawn at `alpha`.
pub fn hud_shadow_faded(alpha: f32) -> TextShadow {
    TextShadow {
        offset: Vec2::splat(metric::HUD_SHADOW_OFFSET),
        color: color::VOID.with_alpha(metric::HUD_SHADOW_ALPHA * alpha),
    }
}

/// HUD warning ramp for a 0..1 level: normal, low (amber), critical (red).
pub fn level_color(fraction: f32) -> Color {
    if fraction <= metric::HUD_CRITICAL {
        color::RED
    } else if fraction <= metric::HUD_LOW {
        color::AMBER
    } else {
        color::HOT
    }
}
