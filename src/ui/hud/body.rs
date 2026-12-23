/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the body is doing, on the HUD: the ring of an item being used,
//! under the aim point, with a word on what came of it, and the stamina
//! bar, a thin line at the bottom centre that is there only while
//! stamina is not full.
//!
//! The game writes [`HudBody`]; nothing here looks at the player.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    visibility::{HudGroup, Ink, hud_text},
};
use crate::ui::theme::{UiAssets, color, metric};

/// The marks of the ring.
const MARKS: usize = 24;
/// The ring's radius and how far under the aim point its centre is.
const RADIUS: f32 = 11.0;
const BELOW: f32 = 34.0;
const MARK: f32 = 2.0;
/// The word sits this far under the aim point.
const WORD_BELOW: f32 = 54.0;
/// The word is this wide a box, centred, so that it does not jump.
const WORD_WIDTH: f32 = 360.0;

/// What the HUD shows of the body.
#[derive(Resource, Debug, Clone, PartialEq, Default)]
pub struct HudBody {
    /// An item is being used: how far along, 0 to 1.
    pub using: Option<f32>,
    /// What came of the last use, while it is worth saying.
    pub said: Option<String>,
    pub stamina: Option<Stamina>,
}

/// The body's stamina, for the bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stamina {
    /// Of the most there can be now, 0 to 1.
    pub share: f32,
    /// Run out, and not yet far enough back to sprint or jump.
    pub spent: bool,
}

impl HudBody {
    /// Something of a use is to be seen.
    pub fn busy(&self) -> bool {
        self.using.is_some() || self.said.is_some()
    }
}

/// A mark of the ring, counted clockwise from the top.
#[derive(Component, Debug, Clone, Copy)]
struct RingMark(usize);

#[derive(Component, Debug, Clone, Copy)]
struct UseWord;

#[derive(Component, Debug, Clone, Copy)]
struct StaminaFill;

/// The stamina bar: its size and how far above the bottom edge it is.
const BAR: Vec2 = Vec2::new(220.0, 3.0);
const BAR_ABOVE: f32 = 58.0;

pub struct BodyPlugin;

impl Plugin for BodyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudBody>().add_systems(
            Update,
            (
                (spawn_use, spawn_stamina)
                    .run_if(rebuild)
                    .in_set(HudSystems::Build),
                (update_use, update_stamina).in_set(HudSystems::Fill),
            ),
        );
    }
}

/// How many marks of the ring are lit at `progress`.
pub fn lit(progress: f32) -> usize {
    (progress.clamp(0.0, 1.0) * MARKS as f32).round() as usize
}

fn spawn_use(mut commands: Commands, ui: Res<UiAssets>, layout: Res<HudLayout>) {
    let group = HudGroup::Use;
    let size = layout.len(MARK);
    let radius = layout.len(RADIUS);
    let root = commands
        .spawn((
            HudRoot(group),
            GlobalZIndex(HUD_Z),
            // A point under the centre of the view; the marks hang off it.
            Node {
                position_type: PositionType::Absolute,
                left: percent(50),
                top: percent(50),
                margin: UiRect::top(layout.px(BELOW)),
                width: px(0),
                height: px(0),
                ..default()
            },
        ))
        .id();
    for index in 0..MARKS {
        let angle = index as f32 / MARKS as f32 * TAU;
        let at = Vec2::new(angle.sin(), -angle.cos()) * radius - Vec2::splat(size / 2.0);
        commands.spawn((
            RingMark(index),
            Node {
                position_type: PositionType::Absolute,
                left: px(at.x),
                top: px(at.y),
                width: px(size),
                height: px(size),
                ..default()
            },
            Ink::new(group, color::STEEL.with_alpha(layout.dim())),
            ChildOf(root),
        ));
    }
    commands.spawn((
        HudRoot(group),
        GlobalZIndex(HUD_Z),
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            top: percent(50),
            width: layout.px(WORD_WIDTH),
            margin: UiRect::left(layout.px(-WORD_WIDTH / 2.0)).with_top(layout.px(WORD_BELOW)),
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(
            UseWord,
            hud_text(
                group,
                "",
                ui.semibold(layout.len(metric::TEXT_ACTION)),
                color::BONE
            ),
        )],
    ));
}

fn update_use(
    body: Res<HudBody>,
    layout: Res<HudLayout>,
    mut marks: Query<(&RingMark, &mut Ink), Without<UseWord>>,
    mut word: Query<&mut Text, With<UseWord>>,
) {
    // With no use the ring is all dim, and so not there.
    let lit = body.using.map(lit);
    for (mark, mut ink) in &mut marks {
        let colour = match lit {
            Some(lit) if mark.0 < lit => color::HOT,
            Some(_) => color::STEEL.with_alpha(layout.dim()),
            None => Color::NONE,
        };
        if ink.color != colour {
            ink.color = colour;
        }
    }
    let said = body.said.as_deref().unwrap_or("");
    for mut text in &mut word {
        if text.0 != said {
            text.0 = said.to_owned();
        }
    }
}

fn spawn_stamina(mut commands: Commands, layout: Res<HudLayout>) {
    let group = HudGroup::Stamina;
    commands.spawn((
        HudRoot(group),
        GlobalZIndex(HUD_Z),
        Node {
            position_type: PositionType::Absolute,
            left: percent(50),
            bottom: layout.px(BAR_ABOVE),
            width: layout.px(BAR.x),
            height: layout.px(BAR.y),
            margin: UiRect::left(layout.px(-BAR.x / 2.0)),
            ..default()
        },
        // The track.
        Ink::new(group, color::STEEL.with_alpha(layout.dim())),
        children![(
            StaminaFill,
            Node {
                width: percent(100),
                height: percent(100),
                ..default()
            },
            Ink::new(group, color::HOT),
        )],
    ));
}

fn update_stamina(body: Res<HudBody>, mut fill: Query<(&mut Node, &mut Ink), With<StaminaFill>>) {
    // Full again, the bar keeps what it showed while it fades.
    let Some(stamina) = body.stamina else {
        return;
    };
    let width = percent(stamina.share.clamp(0.0, 1.0) * 100.0);
    let colour = if stamina.spent {
        color::EMPTY
    } else {
        color::HOT
    };
    for (mut node, mut ink) in &mut fill {
        if node.width != width {
            node.width = width;
        }
        if ink.color != colour {
            ink.color = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_fills_with_the_use() {
        assert_eq!(lit(0.0), 0);
        assert_eq!(lit(0.5), MARKS / 2);
        assert_eq!(lit(1.0), MARKS);
        assert_eq!(lit(7.0), MARKS);
    }
}
