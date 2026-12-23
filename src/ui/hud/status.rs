/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Weather and clock, top left: the local time and the date over the
//! weather and the season, on a translucent dark panel with one divider.
//! [`super::feed`] writes [`HudStatus`].

use bevy::prelude::*;

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    visibility::{HudGroup, Ink, hud_text},
};
use crate::ui::theme::{UiAssets, color, metric};

const GROUP: HudGroup = HudGroup::Status;
const WIDTH: f32 = 203.0;
/// The two rows; together the panel's 69.
const CLOCK_ROW: f32 = 38.0;
const WEATHER_ROW: f32 = 31.0;
const PAD: f32 = 12.0;
const ICON: f32 = 18.0;
const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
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

/// Everything the group shows. `month` is 1 to 12.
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

/// Which value a text of the group shows.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum StatusText {
    Clock,
    Date,
    Weather,
    Season,
}

#[derive(Component)]
struct StatusIcon;

pub struct StatusPlugin;

impl Plugin for StatusPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudStatus>().add_systems(
            Update,
            (
                spawn_status.run_if(rebuild).in_set(HudSystems::Build),
                update_status.in_set(HudSystems::Fill),
            ),
        );
    }
}

fn row(layout: &HudLayout, height: f32) -> Node {
    Node {
        width: percent(100),
        height: layout.px(height),
        padding: UiRect::horizontal(layout.px(PAD)),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    }
}

fn spawn_status(mut commands: Commands, ui: Res<UiAssets>, layout: Res<HudLayout>) {
    let text =
        |kind: StatusText, font: TextFont, tint: Color| (kind, hud_text(GROUP, "", font, tint));
    commands.spawn((
        HudRoot(GROUP),
        GlobalZIndex(HUD_Z),
        Node {
            position_type: PositionType::Absolute,
            top: px(metric::HUD_MARGIN_Y),
            left: px(metric::HUD_MARGIN_X),
            width: layout.px(WIDTH),
            flex_direction: FlexDirection::Column,
            border: UiRect::all(px(metric::HAIRLINE)),
            ..default()
        },
        Ink::panel(GROUP, layout.fill(), layout.line()),
        children![
            (
                row(&layout, CLOCK_ROW),
                children![
                    text(StatusText::Clock, ui.semibold(layout.len(25.0)), color::HOT),
                    text(StatusText::Date, ui.regular(layout.len(13.0)), color::HOT),
                ],
            ),
            (
                Node {
                    border: UiRect::top(px(metric::HAIRLINE)),
                    ..row(&layout, WEATHER_ROW)
                },
                Ink::edge(GROUP, layout.line()),
                children![
                    (
                        Node {
                            align_items: AlignItems::Center,
                            column_gap: layout.px(7.0),
                            ..default()
                        },
                        children![
                            (
                                StatusIcon,
                                Node {
                                    width: layout.px(ICON),
                                    height: layout.px(ICON),
                                    ..default()
                                },
                                ImageNode {
                                    image: ui.weather_clear.clone(),
                                    color: color::HOT,
                                    ..default()
                                },
                                Ink::new(GROUP, color::HOT),
                            ),
                            text(
                                StatusText::Weather,
                                ui.semibold(layout.len(13.0)),
                                color::HOT
                            ),
                        ],
                    ),
                    text(
                        StatusText::Season,
                        ui.semibold(layout.len(13.0)),
                        color::BONE
                    ),
                ],
            ),
        ],
    ));
}

fn update_status(
    status: Res<HudStatus>,
    ui: Res<UiAssets>,
    mut texts: Query<(&StatusText, &mut Text)>,
    mut icons: Query<&mut ImageNode, With<StatusIcon>>,
) {
    for (kind, mut text) in &mut texts {
        let value = match kind {
            StatusText::Clock => status.clock(),
            StatusText::Date => status.date(),
            StatusText::Weather => status.weather.label().to_string(),
            StatusText::Season => status.season.label().to_string(),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
    let image = status.weather.icon(&ui);
    for mut icon in &mut icons {
        if icon.image != image {
            icon.image = image.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_and_date_read_as_printed() {
        let status = HudStatus {
            hour: 7,
            minute: 5,
            day: 15,
            month: 10,
            ..default()
        };
        assert_eq!(status.clock(), "07:05");
        assert_eq!(status.date(), "15 OCT");
        // The two rows are the panel the guide gives.
        assert_eq!(CLOCK_ROW + WEATHER_ROW, 69.0);
    }
}
