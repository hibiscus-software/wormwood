/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Palette, metrics and asset handles, as `docs/ui/WORMWOOD_UI_V3.md` sets
//! them.

use bevy::prelude::*;

/// Logical canvas height every size below is expressed against.
pub const CANVAS_HEIGHT: f32 = 1080.0;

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
    /// The logo's yellow: the menus' selected row and the loading bar
    /// (`docs/ui/menus/WORMWOOD_MENUS.md`).
    pub const GOLD: Color = Color::srgb_u8(0xFB, 0xCA, 0x41);
    /// The loading bar's empty track.
    pub const TRACK: Color = Color::srgb_u8(0x58, 0x5C, 0x54);
    #[expect(dead_code, reason = "of the palette; nothing is critical yet")]
    pub const RED: Color = Color::srgb_u8(0xB5, 0x52, 0x3C);
    /// Warning tints that hold up over dark ground: a low count, and an
    /// empty one or something about to be destroyed.
    pub const LOW: Color = Color::srgb_u8(0xE0, 0xB8, 0x60);
    pub const EMPTY: Color = Color::srgb_u8(0xE4, 0x78, 0x5B);
}

pub mod metric {
    pub const HAIRLINE: f32 = 1.0;
    /// Menu type sizes, logical pixels on the 1080-line canvas.
    pub const TEXT_WORDMARK: f32 = 48.0;
    pub const TEXT_HEADING: f32 = 19.0;
    pub const TEXT_ACTION: f32 = 16.0;
    pub const TEXT_OPTION: f32 = 15.0;
    pub const TEXT_CAPTION: f32 = 13.0;
    pub const TEXT_KEYCAP: f32 = 12.0;
    /// The smallest the canvas is scaled: at it the 13 px secondary text is
    /// 12 physical pixels and the 15 px controls are 14.
    pub const MIN_UI_SCALE: f32 = 12.0 / 13.0;
    /// Gap between the status and weapon groups and the screen's edges.
    pub const HUD_MARGIN_X: f32 = 26.0;
    pub const HUD_MARGIN_Y: f32 = 25.0;
    /// Gap between the minimap and the top and right edges.
    pub const HUD_DIAL_MARGIN: f32 = 16.0;
    /// Fill opacity of the HUD's panels.
    pub const HUD_FILL_ALPHA: f32 = 0.39;
    /// Opacity of HUD hairlines (`STEEL`).
    pub const HUD_LINE_ALPHA: f32 = 0.6;
    /// Opacity and offset of the shadow under HUD text and marks (`VOID`).
    pub const HUD_SHADOW_ALPHA: f32 = 0.8;
    pub const HUD_SHADOW_OFFSET: f32 = 1.0;
    /// Opacity of HUD items that are present but inactive or empty.
    pub const HUD_DIM_ALPHA: f32 = 0.45;
    /// A magazine at or below this share of its capacity is low.
    pub const HUD_LOW: f32 = 0.20;
}

#[derive(Resource)]
pub struct UiAssets {
    pub font_semibold: Handle<Font>,
    pub font_regular: Handle<Font>,
    pub chevron_right: Handle<Image>,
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
            chevron_right: assets.load("ui/textures/decals/chevron_right.png"),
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
