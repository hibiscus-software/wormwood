/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Open compass tape, top centre: ticks every 5 degrees, figures every
//! 30, directions every 45 (a direction takes the place of a figure),
//! under a fixed amber caret, with a shadow and no backing. The bearing
//! in figures shows only on a HUD check or with Exact bearing on.
//! [`super::feed`] sets [`CompassHeading`] from the main camera.

use bevy::prelude::*;

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    visibility::{HudGroup, HudShown, Ink, faded, hud_text, shadow},
};
use crate::ui::theme::{UiAssets, color, metric};

const GROUP: HudGroup = HudGroup::Compass;
const WIDTH: f32 = 380.0;
/// Logical pixels per degree at 100%: 380 px shows 95 degrees.
const PX_PER_DEG: f32 = 4.0;
const HALF_SPAN: f32 = WIDTH / PX_PER_DEG / 2.0;
/// Marks fade out over the last 53 px of each end.
const FADE: f32 = 53.0 / PX_PER_DEG;
/// The tape covers more than a full turn so it never wraps in view.
const TAPE_START: i32 = -60;
const TAPE_END: i32 = 420;
const TICK_MINOR: f32 = 4.0;
const TICK_LABELLED: f32 = 8.0;
const TICK_CARDINAL: f32 = 10.0;
const LABEL_TOP: f32 = 13.0;
const LABEL_WIDTH: f32 = 40.0;
const LABEL_HEIGHT: f32 = 18.0;

/// Where the player is looking, in degrees: 0 = north, 90 = east.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct CompassHeading(pub f32);

/// Heading for a forward vector, with north along -Z and east along +X.
pub fn heading_from_forward(forward: Vec3) -> f32 {
    forward.x.atan2(-forward.z).to_degrees().rem_euclid(360.0)
}

/// What stands at a bearing of the tape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Minor,
    Number(i32),
    Direction(&'static str),
    Cardinal(&'static str),
}

fn mark_at(bearing: i32) -> Mark {
    let bearing = bearing.rem_euclid(360);
    if bearing % 90 == 0 {
        Mark::Cardinal(["N", "E", "S", "W"][(bearing / 90) as usize])
    } else if bearing % 45 == 0 {
        Mark::Direction(["NE", "SE", "SW", "NW"][(bearing / 90) as usize])
    } else if bearing % 30 == 0 {
        Mark::Number(bearing)
    } else {
        Mark::Minor
    }
}

/// The bearing in three figures; 359.6 reads 000.
fn readout(heading: f32) -> String {
    format!("{:03}", heading.rem_euclid(360.0).round() as u32 % 360)
}

#[derive(Component)]
struct CompassTape;
#[derive(Component)]
struct CompassReadout;
/// A tick of the tape, at `deg` on the tape's own scale.
#[derive(Component)]
struct CompassTick {
    deg: f32,
    color: Color,
}
/// A label of the tape.
#[derive(Component)]
struct CompassLabel {
    deg: f32,
    color: Color,
}

pub struct CompassPlugin;

impl Plugin for CompassPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CompassHeading>().add_systems(
            Update,
            (
                spawn_compass.run_if(rebuild).in_set(HudSystems::Build),
                update_compass.in_set(HudSystems::Fill),
            ),
        );
    }
}

fn spawn_compass(mut commands: Commands, ui: Res<UiAssets>, layout: Res<HudLayout>) {
    let root = commands
        .spawn((
            HudRoot(GROUP),
            GlobalZIndex(HUD_Z),
            Node {
                position_type: PositionType::Absolute,
                top: px(metric::HUD_MARGIN_Y),
                left: px(0),
                width: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .id();

    commands.spawn((
        ChildOf(root),
        Node {
            width: layout.px(10.0),
            height: layout.px(6.0),
            margin: UiRect::bottom(layout.px(2.0)),
            ..default()
        },
        ImageNode {
            image: ui.caret_down.clone(),
            color: color::AMBER,
            ..default()
        },
        Ink::new(GROUP, color::AMBER),
    ));

    let strip = commands
        .spawn((
            ChildOf(root),
            Node {
                width: layout.px(WIDTH),
                height: layout.px(LABEL_TOP + LABEL_HEIGHT),
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .id();

    let tape = commands
        .spawn((
            ChildOf(strip),
            CompassTape,
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                left: px(0),
                width: layout.px((TAPE_END - TAPE_START) as f32 * PX_PER_DEG),
                height: percent(100),
                ..default()
            },
        ))
        .id();

    for deg in (TAPE_START..=TAPE_END).step_by(5) {
        let x = (deg - TAPE_START) as f32 * PX_PER_DEG;
        let mark = mark_at(deg);
        let (height, tint) = match mark {
            Mark::Cardinal(_) => (TICK_CARDINAL, color::HOT),
            Mark::Direction(_) | Mark::Number(_) => (TICK_LABELLED, color::HOT),
            Mark::Minor => (TICK_MINOR, color::BONE.with_alpha(0.7)),
        };
        // A tick is a 2 px node with no fill: its left border is the
        // tick, its right border the shadow.
        commands.spawn((
            ChildOf(tape),
            CompassTick {
                deg: deg as f32,
                color: tint,
            },
            Node {
                position_type: PositionType::Absolute,
                left: layout.px(x),
                top: px(0),
                width: px(2.0 * metric::HAIRLINE),
                height: layout.px(height),
                border: UiRect::horizontal(px(metric::HAIRLINE)),
                ..default()
            },
            BorderColor::all(Color::NONE),
        ));

        let (text, font, tint) = match mark {
            Mark::Minor => continue,
            Mark::Cardinal(name) => (name.to_string(), ui.semibold(layout.len(15.0)), color::HOT),
            Mark::Direction(name) => (name.to_string(), ui.semibold(layout.len(12.0)), color::HOT),
            Mark::Number(bearing) => (
                bearing.to_string(),
                ui.regular(layout.len(12.0)),
                color::BONE,
            ),
        };
        commands.spawn((
            ChildOf(tape),
            Node {
                position_type: PositionType::Absolute,
                left: layout.px(x - LABEL_WIDTH / 2.0 + 0.5),
                top: layout.px(LABEL_TOP),
                width: layout.px(LABEL_WIDTH),
                height: layout.px(LABEL_HEIGHT),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            children![(
                CompassLabel {
                    deg: deg as f32,
                    color: tint,
                },
                hud_text(GROUP, text, font, tint),
            )],
        ));
    }

    commands.spawn((
        ChildOf(root),
        CompassReadout,
        Node {
            margin: UiRect::top(layout.px(1.0)),
            display: Display::None,
            ..default()
        },
        hud_text(GROUP, "000", ui.semibold(layout.len(13.0)), color::HOT),
    ));
}

fn update_compass(
    heading: Res<CompassHeading>,
    shown: Res<HudShown>,
    layout: Res<HudLayout>,
    mut tape: Single<&mut Node, (With<CompassTape>, Without<CompassReadout>)>,
    mut ticks: Query<(&CompassTick, &mut BorderColor)>,
    mut labels: Query<(&CompassLabel, &mut Ink)>,
    readout_line: Single<(&mut Text, &mut Node), With<CompassReadout>>,
) {
    let strength = shown.of(GROUP);
    if strength <= 0.0 {
        return;
    }
    let h = heading.0.rem_euclid(360.0);
    let fade = |deg: f32| ((HALF_SPAN - (deg - h).abs()) / FADE).clamp(0.0, 1.0);

    let left = layout.px(WIDTH / 2.0 - (h - TAPE_START as f32) * PX_PER_DEG);
    if tape.left != left {
        tape.left = left;
    }

    for (tick, mut border) in &mut ticks {
        let fade = fade(tick.deg) * strength;
        let lines = BorderColor {
            left: faded(tick.color, fade),
            right: shadow(fade),
            top: Color::NONE,
            bottom: Color::NONE,
        };
        if *border != lines {
            *border = lines;
        }
    }

    for (label, mut ink) in &mut labels {
        let tint = faded(label.color, fade(label.deg));
        if ink.color != tint {
            ink.color = tint;
        }
    }

    let (mut text, mut node) = readout_line.into_inner();
    let display = if shown.exact_bearing {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
    let value = readout(h);
    if shown.exact_bearing && text.0 != value {
        text.0 = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_from_the_view() {
        assert_eq!(heading_from_forward(Vec3::NEG_Z), 0.0);
        assert_eq!(heading_from_forward(Vec3::X), 90.0);
        assert_eq!(heading_from_forward(Vec3::Z), 180.0);
        assert_eq!(heading_from_forward(Vec3::NEG_X), 270.0);
    }

    #[test]
    fn directions_take_the_place_of_figures() {
        assert_eq!(mark_at(0), Mark::Cardinal("N"));
        assert_eq!(mark_at(360), Mark::Cardinal("N"));
        assert_eq!(mark_at(-90), Mark::Cardinal("W"));
        assert_eq!(mark_at(90), Mark::Cardinal("E"));
        assert_eq!(mark_at(45), Mark::Direction("NE"));
        assert_eq!(mark_at(315), Mark::Direction("NW"));
        assert_eq!(mark_at(30), Mark::Number(30));
        assert_eq!(mark_at(330), Mark::Number(330));
        // 15 and 75 are ticks only.
        assert_eq!(mark_at(15), Mark::Minor);
        assert_eq!(mark_at(75), Mark::Minor);
    }

    #[test]
    fn the_bearing_turns_over_at_north() {
        assert_eq!(readout(0.0), "000");
        assert_eq!(readout(7.4), "007");
        assert_eq!(readout(359.4), "359");
        assert_eq!(readout(359.6), "000");
        assert_eq!(readout(-0.2), "000");
    }

    #[test]
    fn the_tape_reaches_past_the_view_at_every_heading() {
        assert!(TAPE_START as f32 <= 0.0 - HALF_SPAN);
        assert!(TAPE_END as f32 >= 360.0 + HALF_SPAN);
    }
}
