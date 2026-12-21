/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Open compass tape, top centre: ticks, labels and a bearing float over the
//! world with a drop shadow and no backing. [`super::feed`] sets
//! [`CompassHeading`] from the main camera every frame.

use bevy::prelude::*;

use super::{HUD_Z, HudRoot};
use crate::ui::theme::{UiAssets, color, hud_shadow, metric};

const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 30.0;
/// Logical pixels per degree; 440 px shows 110 degrees.
const PX_PER_DEG: f32 = 4.0;
/// Marks fade out over the last `FADE` degrees before the strip ends.
const HALF_SPAN: f32 = WIDTH / PX_PER_DEG / 2.0;
const FADE: f32 = 25.0;
/// The tape covers more than a full turn so it never needs to wrap mid-view.
const TAPE_START: i32 = -90;
const TAPE_END: i32 = 450;
const LABEL_WIDTH: f32 = 40.0;

/// Where the player is looking, in degrees: 0 = north, 90 = east.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct CompassHeading(pub f32);

/// Heading for a forward vector, with north along -Z and east along +X.
pub fn heading_from_forward(forward: Vec3) -> f32 {
    forward.x.atan2(-forward.z).to_degrees().rem_euclid(360.0)
}

#[derive(Component)]
pub struct CompassTape;

#[derive(Component)]
pub struct CompassReadout;

/// A tick or label on the tape, at `deg` on the tape's own scale.
#[derive(Component)]
pub struct CompassMark {
    deg: f32,
    color: Color,
}

pub struct CompassPlugin;

impl Plugin for CompassPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CompassHeading>()
            .add_systems(Startup, spawn_compass)
            .add_systems(Update, update_compass);
    }
}

fn spawn_compass(mut commands: Commands, ui: Res<UiAssets>) {
    let root = commands
        .spawn((
            HudRoot,
            GlobalZIndex(HUD_Z),
            Node {
                position_type: PositionType::Absolute,
                top: px(metric::HUD_MARGIN - 2.0),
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
            width: px(10),
            height: px(6),
            margin: UiRect::bottom(px(2)),
            ..default()
        },
        ImageNode {
            image: ui.caret_down.clone(),
            color: color::AMBER,
            ..default()
        },
    ));

    let strip = commands
        .spawn((
            ChildOf(root),
            Node {
                width: px(WIDTH),
                height: px(HEIGHT),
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
                width: px((TAPE_END - TAPE_START) as f32 * PX_PER_DEG),
                height: percent(100),
                ..default()
            },
        ))
        .id();

    for deg in (TAPE_START..=TAPE_END).step_by(5) {
        let x = (deg - TAPE_START) as f32 * PX_PER_DEG;
        let bearing = deg.rem_euclid(360);
        let (height, tint) = if bearing % 90 == 0 {
            (10.0, color::HOT)
        } else if bearing % 15 == 0 {
            (7.0, color::HOT)
        } else {
            (4.0, color::BONE.with_alpha(0.7))
        };
        // A tick is a 2px node with no fill: the left border is the tick,
        // the right border is its shadow.
        commands.spawn((
            ChildOf(tape),
            CompassTick,
            CompassMark {
                deg: deg as f32,
                color: tint,
            },
            Node {
                position_type: PositionType::Absolute,
                left: px(x),
                top: px(0),
                width: px(2.0 * metric::HAIRLINE),
                height: px(height),
                border: UiRect::horizontal(px(metric::HAIRLINE)),
                ..default()
            },
            BorderColor::all(Color::NONE),
        ));

        if bearing % 15 != 0 {
            continue;
        }
        let (text, font, tint) = if bearing % 90 == 0 {
            (
                ["N", "E", "S", "W"][(bearing / 90) as usize].to_string(),
                ui.semibold(13.0),
                color::HOT,
            )
        } else if bearing % 45 == 0 {
            (
                ["NE", "SE", "SW", "NW"][(bearing / 90) as usize].to_string(),
                ui.semibold(11.0),
                color::BONE,
            )
        } else {
            (bearing.to_string(), ui.regular(10.0), color::BONE)
        };
        commands.spawn((
            ChildOf(tape),
            CompassMark {
                deg: deg as f32,
                color: tint,
            },
            Node {
                position_type: PositionType::Absolute,
                left: px(x - LABEL_WIDTH / 2.0 + 0.5),
                top: px(11),
                width: px(LABEL_WIDTH),
                height: px(18),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            children![(
                CompassLabel,
                Text::new(text),
                font,
                TextColor(tint),
                hud_shadow()
            )],
        ));
    }

    commands.spawn((
        ChildOf(root),
        CompassReadout,
        Node {
            margin: UiRect::top(px(2)),
            ..default()
        },
        Text::new("000\u{b0}"),
        ui.semibold(13.0),
        TextColor(color::HOT),
        hud_shadow(),
    ));
}

#[derive(Component)]
struct CompassTick;

#[derive(Component)]
struct CompassLabel;

fn update_compass(
    heading: Res<CompassHeading>,
    mut tape: Single<&mut Node, With<CompassTape>>,
    mut ticks: Query<(&CompassMark, &mut BorderColor), With<CompassTick>>,
    labelled: Query<(&CompassMark, &Children), Without<CompassTick>>,
    mut labels: Query<(&mut TextColor, &mut TextShadow), With<CompassLabel>>,
    mut readout: Single<&mut Text, With<CompassReadout>>,
) {
    let h = heading.0.rem_euclid(360.0);
    let fade = |deg: f32| ((HALF_SPAN - (deg - h).abs()) / FADE).clamp(0.0, 1.0);
    let shadow = |fade: f32| color::VOID.with_alpha(metric::HUD_SHADOW_ALPHA * fade);

    let left = px(WIDTH / 2.0 - (h - TAPE_START as f32) * PX_PER_DEG);
    if tape.left != left {
        tape.left = left;
    }

    for (mark, mut border) in &mut ticks {
        let fade = fade(mark.deg);
        let lines = BorderColor {
            left: mark.color.with_alpha(mark.color.alpha() * fade),
            right: shadow(fade),
            top: Color::NONE,
            bottom: Color::NONE,
        };
        if *border != lines {
            *border = lines;
        }
    }

    for (mark, children) in &labelled {
        let fade = fade(mark.deg);
        for child in children.iter() {
            if let Ok((mut text, mut text_shadow)) = labels.get_mut(child) {
                text.set_if_neq(TextColor(mark.color.with_alpha(fade)));
                let color = shadow(fade);
                if text_shadow.color != color {
                    text_shadow.color = color;
                }
            }
        }
    }

    let value = format!("{:03}\u{b0}", h.round() as u32 % 360);
    if readout.0 != value {
        readout.0 = value;
    }
}
