/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The vehicle condition panel (`docs/ui/WORMWOOD_UI_V3.md`, "Vehicle
//! condition"; handoff U1): while a vehicle is inspected (its hood up
//! and the player at its engine), a read-only panel under the weather
//! block says how it stands, grouped as its engine, its fluids and its
//! wheels. It took the place of the single list of handoff V6. Nothing
//! is done through it.
//!
//! Set to Contextual it shows what is wrong and the fluid levels, and a
//! HUD check opens it to every line; set to Full it shows every line;
//! set to Off it never shows. The panel hangs under the weather block's
//! place whether or not that block is showing.
//!
//! The game writes [`HudCondition`] (`feed`); nothing here knows what a
//! vehicle is made of.

use bevy::prelude::*;

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    visibility::{HudGroup, HudShown, Ink, hud_text},
};
use crate::{
    core::{Settings, VehicleCondition},
    ui::theme::{UiAssets, color, metric},
};

const GROUP: HudGroup = HudGroup::Condition;
/// The weather block's height: the panel hangs under where it is.
const WEATHER_BLOCK: f32 = 69.0;
/// The gap under the weather block, and the least it shrinks to when
/// the view is too short for the whole panel.
const GAP: (f32, f32) = (48.0, 16.0);
const WIDTH: f32 = 254.0;
const SIDE_PAD: f32 = 10.0;
const BOTTOM_PAD: f32 = 8.0;
const ROW: f32 = 22.0;
/// The room over and under a heading.
const HEADING_MARGIN: (f32, f32) = (11.0, 4.0);
const HEADING_TEXT: f32 = 12.0;
const ROW_TEXT: f32 = 14.0;
/// Fill of the panel, and with high contrast on.
const FILL: f32 = 0.72;
const FILL_CONTRAST: f32 = 0.92;
/// The most lines the panel has, headings among them.
pub const LINES: usize = 24;

/// How a line reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// As it should be.
    Fitted,
    /// Not there: the word and the warning tint.
    Missing,
    /// There and no use: the caution tint.
    Poor,
    /// A level in figures.
    Level,
}

/// One line: what it is and how it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub value: String,
    pub tone: Tone,
}

impl Entry {
    /// Shown in the short form: something is wrong, or it is a level.
    fn matters(&self) -> bool {
        self.tone != Tone::Fitted
    }
}

/// The lines of one system of the vehicle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub entries: Vec<Entry>,
}

/// The condition to show, while a vehicle is inspected.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Default)]
pub struct HudCondition(pub Option<Vec<Section>>);

/// A line of the panel as it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line<'a> {
    Heading(&'a str),
    Entry(&'a Entry),
}

/// The lines to draw: every one when `full`, otherwise what is wrong and
/// the levels. A group with nothing to show has no heading either.
pub fn lines(sections: &[Section], full: bool) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    for section in sections {
        let shown: Vec<&Entry> = section
            .entries
            .iter()
            .filter(|entry| full || entry.matters())
            .collect();
        if shown.is_empty() {
            continue;
        }
        lines.push(Line::Heading(&section.title));
        lines.extend(shown.into_iter().map(Line::Entry));
    }
    lines
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// A line as a heading: its row and its words.
    Heading(usize),
    HeadingText(usize),
    /// A line as an entry: its row, its name and its value.
    Row(usize),
    Name(usize),
    Value(usize),
}

pub struct ConditionPlugin;

impl Plugin for ConditionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudCondition>().add_systems(
            Update,
            (
                spawn.run_if(rebuild).in_set(HudSystems::Build),
                update.in_set(HudSystems::Fill),
            ),
        );
    }
}

fn spawn(mut commands: Commands, ui: Res<UiAssets>, layout: Res<HudLayout>) {
    let layout = &*layout;
    // A column down the left edge: the weather block's place, the gap,
    // the panel. Short of room, only the gap gives.
    let column = commands
        .spawn((
            HudRoot(GROUP),
            GlobalZIndex(HUD_Z),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: px(metric::HUD_MARGIN_X),
                top: px(metric::HUD_MARGIN_Y),
                bottom: px(metric::HUD_MARGIN_Y),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                ..default()
            },
            children![
                Node {
                    height: layout.px(WEATHER_BLOCK),
                    flex_shrink: 0.0,
                    ..default()
                },
                Node {
                    height: layout.px(GAP.0),
                    min_height: layout.px(GAP.1),
                    flex_shrink: 1.0,
                    ..default()
                },
            ],
        ))
        .id();
    let fill = color::VOID.with_alpha(if layout.contrast { FILL_CONTRAST } else { FILL });
    let panel = commands
        .spawn((
            ChildOf(column),
            Node {
                min_width: layout.px(WIDTH),
                padding: UiRect::horizontal(layout.px(SIDE_PAD)).with_bottom(layout.px(BOTTOM_PAD)),
                border: UiRect::all(px(metric::HAIRLINE)),
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                ..default()
            },
            Ink::panel(GROUP, fill, layout.line()),
        ))
        .id();
    for line in 0..LINES {
        // Each line can be a heading with its rule or an entry.
        commands.spawn((
            Part::Heading(line),
            ChildOf(panel),
            Node {
                margin: UiRect::top(layout.px(HEADING_MARGIN.0))
                    .with_bottom(layout.px(HEADING_MARGIN.1)),
                column_gap: layout.px(10.0),
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            children![
                (
                    Part::HeadingText(line),
                    hud_text(
                        GROUP,
                        "",
                        ui.semibold(layout.len(HEADING_TEXT)),
                        color::BONE.with_alpha(0.85)
                    ),
                ),
                (
                    Node {
                        flex_grow: 1.0,
                        height: px(metric::HAIRLINE),
                        ..default()
                    },
                    Ink::new(GROUP, layout.line()),
                ),
            ],
        ));
        commands.spawn((
            Part::Row(line),
            ChildOf(panel),
            Node {
                height: layout.px(ROW),
                column_gap: layout.px(30.0),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            children![
                (
                    Part::Name(line),
                    hud_text(GROUP, "", ui.regular(layout.len(ROW_TEXT)), color::BONE),
                ),
                (
                    Part::Value(line),
                    hud_text(GROUP, "", ui.semibold(layout.len(ROW_TEXT)), color::HOT),
                ),
            ],
        ));
    }
}

type Parts<'a> = (
    &'a Part,
    Option<&'a mut Node>,
    Option<&'a mut Text>,
    Option<&'a mut Ink>,
);

fn update(
    condition: Res<HudCondition>,
    settings: Res<Settings>,
    hud: Res<HudShown>,
    mut parts: Query<Parts>,
) {
    // With nothing inspected the panel is not drawn and keeps what it
    // said.
    let Some(sections) = &condition.0 else {
        return;
    };
    let full = settings.interface.vehicle_condition == VehicleCondition::Full || hud.checking;
    let lines = lines(sections, full);
    for (part, node, text, ink) in &mut parts {
        let (Part::Heading(at)
        | Part::HeadingText(at)
        | Part::Row(at)
        | Part::Name(at)
        | Part::Value(at)) = *part;
        let line = lines.get(at).copied();
        let heading = match line {
            Some(Line::Heading(title)) => Some(title),
            _ => None,
        };
        let entry = match line {
            Some(Line::Entry(entry)) => Some(entry),
            _ => None,
        };
        let mut shown: Option<bool> = None;
        let mut says: Option<String> = None;
        let mut tint: Option<Color> = None;
        match part {
            Part::Heading(_) => shown = Some(heading.is_some()),
            Part::Row(_) => shown = Some(entry.is_some()),
            Part::HeadingText(_) => says = heading.map(str::to_uppercase),
            Part::Name(_) => says = entry.map(|entry| entry.name.clone()),
            Part::Value(_) => {
                if let Some(entry) = entry {
                    says = Some(entry.value.clone());
                    tint = Some(match entry.tone {
                        Tone::Missing => color::EMPTY,
                        Tone::Poor => color::LOW,
                        Tone::Fitted | Tone::Level => color::HOT,
                    });
                }
            }
        }
        if let (Some(shown), Some(mut node)) = (shown, node) {
            let display = if shown { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
        }
        if let (Some(says), Some(mut text)) = (says, text)
            && text.0 != says
        {
            text.0 = says;
        }
        if let (Some(colour), Some(mut ink)) = (tint, ink)
            && ink.color != colour
        {
            ink.color = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, value: &str, tone: Tone) -> Entry {
        Entry {
            name: name.to_owned(),
            value: value.to_owned(),
            tone,
        }
    }

    fn section(title: &str, entries: Vec<Entry>) -> Section {
        Section {
            title: title.to_owned(),
            entries,
        }
    }

    /// The guide's bare jeep.
    fn bare() -> Vec<Section> {
        vec![
            section(
                "Engine",
                vec![
                    entry("Battery", "Missing", Tone::Missing),
                    entry("Radiator", "Missing", Tone::Missing),
                    entry("Spark plugs", "Missing", Tone::Missing),
                ],
            ),
            section(
                "Fluids",
                vec![
                    entry("Oil", "0.0 / 5.8 L", Tone::Level),
                    entry("Left tank", "0.0 / 39 L", Tone::Level),
                    entry("Right tank", "0.0 / 39 L", Tone::Level),
                ],
            ),
            section(
                "Wheels",
                vec![
                    entry("Front left", "Missing", Tone::Missing),
                    entry("Front right", "Fitted", Tone::Fitted),
                    entry("Rear left", "Fitted", Tone::Fitted),
                    entry("Rear right", "Missing", Tone::Missing),
                    entry("Spare", "Fitted", Tone::Fitted),
                ],
            ),
        ]
    }

    fn named<'a>(lines: &[Line<'a>]) -> Vec<&'a str> {
        lines
            .iter()
            .map(|line| match line {
                Line::Heading(title) => *title,
                Line::Entry(entry) => entry.name.as_str(),
            })
            .collect()
    }

    /// The short form is the faults and the levels; the full one is the
    /// guide's eleven lines under their three headings.
    #[test]
    fn the_short_form_is_faults_and_levels() {
        let sections = bare();
        assert_eq!(
            named(&lines(&sections, false)),
            [
                "Engine",
                "Battery",
                "Radiator",
                "Spark plugs",
                "Fluids",
                "Oil",
                "Left tank",
                "Right tank",
                "Wheels",
                "Front left",
                "Rear right",
            ]
        );
        let full = lines(&sections, true);
        assert_eq!(full.len(), 3 + 11);
        assert!(full.len() <= LINES);
        assert_eq!(
            named(&full)[9..],
            [
                "Front left",
                "Front right",
                "Rear left",
                "Rear right",
                "Spare"
            ]
        );
    }

    /// A group with nothing wrong has no heading in the short form; the
    /// levels are always there.
    #[test]
    fn a_group_without_faults_is_left_out() {
        let mut sections = bare();
        for group in [0, 2] {
            for entry in &mut sections[group].entries {
                *entry = super::Entry {
                    value: "Fitted".to_owned(),
                    tone: Tone::Fitted,
                    ..entry.clone()
                };
            }
        }
        assert_eq!(
            named(&lines(&sections, false)),
            ["Fluids", "Oil", "Left tank", "Right tank"]
        );
        assert_eq!(lines(&sections, true).len(), 3 + 11);
        // A flat battery is a fault and brings its group back.
        sections[0].entries[0] = entry("Battery", "Flat", Tone::Poor);
        assert_eq!(named(&lines(&sections, false))[..2], ["Engine", "Battery"]);
    }

    /// The panel's top is the guide's 142 at 100%: the margin, the
    /// weather block and the gap.
    #[test]
    fn the_panel_hangs_under_the_weather_block() {
        assert_eq!(metric::HUD_MARGIN_Y + WEATHER_BLOCK + GAP.0, 142.0);
        assert_eq!(GAP.1, 16.0);
    }
}
