/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The parts list (handoff V6, step 7): with a vehicle's hood up and the
//! player at its engine, a read-only panel names each part and fluid
//! with its state. It stands to the left of the view, clear of the parts
//! being looked at; a missing part reads in the warning tint. Nothing is
//! done through it. The game writes [`HudParts`] (`feed`).

use bevy::prelude::*;

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    visibility::{HudGroup, Ink, hud_text},
};
use crate::ui::theme::{UiAssets, color, metric};

/// The most lines the panel has.
pub const LINES: usize = 12;
const LINE_HEIGHT: f32 = 22.0;
const WIDTH: f32 = 300.0;
const PAD: Vec2 = Vec2::new(10.0, 7.0);
/// The panel's left edge and top, as shares of the view.
const PLACE: (f32, f32) = (5.0, 30.0);

/// One line: what it is, how it is, and whether it is missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartLine {
    pub name: String,
    pub value: String,
    pub missing: bool,
}

/// The list to show, when there is one.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Default)]
pub struct HudParts(pub Option<Vec<PartLine>>);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct Panel;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Row(usize),
    Name(usize),
    Value(usize),
}

pub struct PartsPlugin;

impl Plugin for PartsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudParts>().add_systems(
            Update,
            (
                spawn.run_if(rebuild).in_set(HudSystems::Build),
                update.in_set(HudSystems::Fill),
            ),
        );
    }
}

fn spawn(mut commands: Commands, ui: Res<UiAssets>, layout: Res<HudLayout>) {
    let group = HudGroup::Prompt;
    let panel = commands
        .spawn((
            HudRoot(group),
            Panel,
            GlobalZIndex(HUD_Z),
            Node {
                position_type: PositionType::Absolute,
                left: percent(PLACE.0),
                top: percent(PLACE.1),
                width: layout.px(WIDTH),
                padding: UiRect::axes(layout.px(PAD.x), layout.px(PAD.y)),
                border: UiRect::all(px(metric::HAIRLINE)),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
            Ink::panel(group, layout.fill(), layout.line()),
        ))
        .id();
    for line in 0..LINES {
        commands.spawn((
            Part::Row(line),
            ChildOf(panel),
            Node {
                height: layout.px(LINE_HEIGHT),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            },
            children![
                (
                    Part::Name(line),
                    hud_text(
                        group,
                        "",
                        ui.semibold(layout.len(metric::TEXT_CAPTION)),
                        color::BONE
                    ),
                ),
                (
                    Part::Value(line),
                    hud_text(
                        group,
                        "",
                        ui.semibold(layout.len(metric::TEXT_CAPTION)),
                        color::HOT
                    ),
                ),
            ],
        ));
    }
}

fn update(
    list: Res<HudParts>,
    mut panel: Query<&mut Node, (With<Panel>, Without<Part>)>,
    mut parts: Query<(&Part, &mut Node, Option<&mut Text>, Option<&mut Ink>)>,
) {
    let show = |node: &mut Mut<Node>, shown: bool| {
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    };
    for mut node in &mut panel {
        show(&mut node, list.0.is_some());
    }
    let Some(lines) = &list.0 else {
        return;
    };
    for (part, mut node, text, ink) in &mut parts {
        let (Part::Row(slot) | Part::Name(slot) | Part::Value(slot)) = *part;
        let line = lines.get(slot);
        let (value, colour) = match part {
            Part::Row(_) => {
                show(&mut node, line.is_some());
                continue;
            }
            Part::Name(_) => (
                line.map(|line| line.name.to_uppercase()),
                color::BONE.with_alpha(0.8),
            ),
            Part::Value(_) => (
                line.map(|line| line.value.clone()),
                if line.is_some_and(|line| line.missing) {
                    color::EMPTY
                } else {
                    color::HOT
                },
            ),
        };
        let value = value.unwrap_or_default();
        if let Some(mut text) = text
            && text.0 != value
        {
            text.0 = value;
        }
        if let Some(mut ink) = ink
            && ink.color != colour
        {
            ink.color = colour;
        }
    }
}
