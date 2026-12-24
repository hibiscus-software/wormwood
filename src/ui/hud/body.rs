/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the body is doing, on the HUD: the stamina bar, a thin line at
//! the bottom centre that is there only while stamina is not full. (The
//! ring of an item being used is work like any other and is drawn at the
//! aim point, `aim`.)
//!
//! The game writes [`HudBody`]; nothing here looks at the player.

use bevy::prelude::*;

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    visibility::{HudGroup, Ink},
};
use crate::ui::theme::color;

/// What the HUD shows of the body.
#[derive(Resource, Debug, Clone, PartialEq, Default)]
pub struct HudBody {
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
                spawn_stamina.run_if(rebuild).in_set(HudSystems::Build),
                update_stamina.in_set(HudSystems::Fill),
            ),
        );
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
