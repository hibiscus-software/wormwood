/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Status block, top right: clock and date over weather and season, on a
//! barely-there panel with shadowed text. [`super::feed`] writes
//! [`HudStatus`]; the block redraws when it changes.

use bevy::prelude::*;

use super::{HUD_Z, HudRoot};
use crate::ui::theme::{UiAssets, color, hud_shadow, metric};

const WIDTH: f32 = 208.0;
const CLOCK_ROW: f32 = 34.0;
const WEATHER_ROW: f32 = 24.0;
const PAD: f32 = 10.0;
const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[expect(dead_code, reason = "precipitation has no source yet")]
pub enum Weather {
    #[default]
    Clear,
    Overcast,
    Fog,
    Rain,
    Storm,
    Snow,
}

impl Weather {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "CLEAR",
            Self::Overcast => "OVERCAST",
            Self::Fog => "FOG",
            Self::Rain => "RAIN",
            Self::Storm => "STORM",
            Self::Snow => "SNOW",
        }
    }

    pub fn icon(self, ui: &UiAssets) -> Handle<Image> {
        match self {
            Self::Clear => &ui.weather_clear,
            Self::Overcast => &ui.weather_overcast,
            Self::Fog => &ui.weather_fog,
            Self::Rain => &ui.weather_rain,
            Self::Storm => &ui.weather_storm,
            Self::Snow => &ui.weather_snow,
        }
        .clone()
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[expect(dead_code, reason = "the world is held in October until seasons exist")]
pub enum Season {
    #[default]
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub fn label(self) -> &'static str {
        match self {
            Self::Spring => "SPRING",
            Self::Summer => "SUMMER",
            Self::Autumn => "AUTUMN",
            Self::Winter => "WINTER",
        }
    }
}

/// Everything the status block shows. `month` is 1 to 12.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudStatus {
    pub hour: u8,
    pub minute: u8,
    pub day: u8,
    pub month: u8,
    pub weather: Weather,
    pub season: Season,
}

impl Default for HudStatus {
    fn default() -> Self {
        Self {
            hour: 12,
            minute: 0,
            day: 1,
            month: 1,
            weather: Weather::default(),
            season: Season::default(),
        }
    }
}

impl HudStatus {
    pub fn clock(&self) -> String {
        format!("{:02}:{:02}", self.hour % 24, self.minute % 60)
    }

    pub fn date(&self) -> String {
        format!(
            "{} {}",
            self.day,
            MONTHS[(self.month.clamp(1, 12) - 1) as usize]
        )
    }
}

#[derive(Component)]
pub struct StatusClock;
#[derive(Component)]
pub struct StatusDate;
#[derive(Component)]
pub struct StatusWeatherIcon;
#[derive(Component)]
pub struct StatusWeather;
#[derive(Component)]
pub struct StatusSeason;

pub struct StatusPlugin;

impl Plugin for StatusPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudStatus>()
            .add_systems(Startup, spawn_status)
            .add_systems(Update, update_status.run_if(resource_changed::<HudStatus>));
    }
}

fn row(height: f32) -> Node {
    Node {
        width: percent(100),
        height: px(height),
        padding: UiRect::horizontal(px(PAD - metric::HAIRLINE)),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    }
}

fn spawn_status(mut commands: Commands, ui: Res<UiAssets>, status: Res<HudStatus>) {
    commands.spawn((
        HudRoot,
        GlobalZIndex(HUD_Z),
        Node {
            position_type: PositionType::Absolute,
            top: px(metric::HUD_MARGIN),
            right: px(metric::HUD_MARGIN),
            width: px(WIDTH),
            flex_direction: FlexDirection::Column,
            border: UiRect::all(px(metric::HAIRLINE)),
            ..default()
        },
        BackgroundColor(color::VOID.with_alpha(metric::HUD_FILL_ALPHA)),
        BorderColor::all(color::STEEL.with_alpha(metric::HUD_LINE_ALPHA)),
        children![
            (
                row(CLOCK_ROW - metric::HAIRLINE),
                children![
                    (
                        StatusClock,
                        Text::new(status.clock()),
                        ui.semibold(22.0),
                        TextColor(color::HOT),
                        hud_shadow(),
                    ),
                    (
                        StatusDate,
                        Text::new(status.date()),
                        ui.regular(12.0),
                        TextColor(color::HOT),
                        hud_shadow(),
                    ),
                ],
            ),
            (
                Node {
                    border: UiRect::top(px(metric::HAIRLINE)),
                    ..row(WEATHER_ROW)
                },
                BorderColor::all(color::STEEL.with_alpha(metric::HUD_LINE_ALPHA)),
                children![
                    (
                        Node {
                            align_items: AlignItems::Center,
                            column_gap: px(5),
                            ..default()
                        },
                        children![
                            (
                                StatusWeatherIcon,
                                Node {
                                    width: px(16),
                                    height: px(16),
                                    ..default()
                                },
                                ImageNode {
                                    image: status.weather.icon(&ui),
                                    color: color::HOT,
                                    ..default()
                                },
                            ),
                            (
                                StatusWeather,
                                Text::new(status.weather.label()),
                                ui.semibold(11.0),
                                TextColor(color::HOT),
                                hud_shadow(),
                            ),
                        ],
                    ),
                    (
                        StatusSeason,
                        Text::new(status.season.label()),
                        ui.semibold(11.0),
                        TextColor(color::BONE),
                        hud_shadow(),
                    ),
                ],
            ),
        ],
    ));
}

/// One text of the block, kept disjoint from the others.
type StatusText<'w, 's, T, A, B, C> =
    Single<'w, 's, &'static mut Text, (With<T>, Without<A>, Without<B>, Without<C>)>;

fn update_status(
    status: Res<HudStatus>,
    ui: Res<UiAssets>,
    mut clock: StatusText<StatusClock, StatusDate, StatusWeather, StatusSeason>,
    mut date: StatusText<StatusDate, StatusClock, StatusWeather, StatusSeason>,
    mut weather: StatusText<StatusWeather, StatusClock, StatusDate, StatusSeason>,
    mut season: StatusText<StatusSeason, StatusClock, StatusDate, StatusWeather>,
    mut icon: Single<&mut ImageNode, With<StatusWeatherIcon>>,
) {
    fn set(text: &mut Text, value: String) {
        if text.0 != value {
            text.0 = value;
        }
    }
    set(&mut clock, status.clock());
    set(&mut date, status.date());
    set(&mut weather, status.weather.label().to_string());
    set(&mut season, status.season.label().to_string());
    let image = status.weather.icon(&ui);
    if icon.image != image {
        icon.image = image;
    }
}
