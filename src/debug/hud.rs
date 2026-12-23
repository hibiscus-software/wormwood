/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Example data for the parts of the HUD the game cannot feed yet: there
//! are no weapons and nothing to interact with, so the weapon panel and
//! the interaction prompt would otherwise never be seen.
//!
//! `WORMWOOD_HUD_EXAMPLE=<what>[,<what>...]` puts the examples of
//! `docs/ui/WORMWOOD_UI_V3.md` on the HUD for a run: `weapon` (24 of 30,
//! auto), `low` (6 of 30, semi) or `empty` (0 of 30, safe), and `prompt`
//! ("[F] Take gauze").
//!
//! The same variable puts interface settings on for the run, whatever the
//! settings file says: `always` (every group all the time), `scale=<n>`,
//! `opacity=<n>`, `contrast`, `bearing` and `crosshair`. They are set as
//! the game is entered, after the HUD was first built, so a new scale is
//! seen to rebuild it. Applying settings in the menu during such a run
//! saves them.

use bevy::prelude::*;

use crate::{
    app::AppState,
    core::{Crosshair, HudVisibility, Settings},
    ui::hud::{
        aim::{HudPrompt, Prompt},
        weapon::{FireMode, HudWeapon, Weapon},
    },
};

const ENV_VAR: &str = "WORMWOOD_HUD_EXAMPLE";

/// Interface settings to put on for the run, once the game is entered.
#[derive(Resource, Default)]
struct Forced {
    always: bool,
    scale: Option<f32>,
    opacity: Option<f32>,
    contrast: bool,
    bearing: bool,
    crosshair: bool,
}

pub(super) fn build(app: &mut App) {
    let Ok(wanted) = std::env::var(ENV_VAR) else {
        return;
    };
    let mut forced = Forced::default();
    let number = |text: &str| {
        text.parse::<f32>()
            .unwrap_or_else(|_| panic!("{ENV_VAR}: {text:?} is not a number"))
    };
    for what in wanted.split(',').map(str::trim) {
        let weapon = |rounds: u32, fire_mode: FireMode, reserve: u32, frag: u32, smoke: u32| {
            HudWeapon(Some(Weapon {
                rounds,
                fire_mode,
                reserve,
                frag,
                smoke,
                ..Weapon::example()
            }))
        };
        match what.split_once('=').unwrap_or((what, "")) {
            ("weapon", "") => _ = app.insert_resource(HudWeapon(Some(Weapon::example()))),
            ("low", "") => _ = app.insert_resource(weapon(6, FireMode::Semi, 30, 1, 0)),
            ("empty", "") => _ = app.insert_resource(weapon(0, FireMode::Safe, 0, 0, 0)),
            ("prompt", "") => {
                app.insert_resource(HudPrompt(Some(Prompt {
                    key: KeyCode::KeyF,
                    verb: "Pick up".into(),
                    name: "Gauze bandage roll".into(),
                    refused: false,
                })));
            }
            ("always", "") => forced.always = true,
            ("contrast", "") => forced.contrast = true,
            ("bearing", "") => forced.bearing = true,
            ("crosshair", "") => forced.crosshair = true,
            ("scale", value) => forced.scale = Some(number(value)),
            ("opacity", value) => forced.opacity = Some(number(value)),
            _ => panic!(
                "{ENV_VAR} takes weapon, low, empty, prompt, always, contrast, bearing, \
                 crosshair, scale=<n> and opacity=<n>, got {what:?}"
            ),
        }
    }
    info!("HUD examples: {wanted}");
    app.insert_resource(forced)
        .add_systems(OnEnter(AppState::InGame), force);
}

fn force(forced: Res<Forced>, mut settings: ResMut<Settings>) {
    let interface = &mut settings.interface;
    if forced.always {
        interface.show_hud = true;
        for group in [
            &mut interface.status,
            &mut interface.compass,
            &mut interface.minimap,
            &mut interface.weapon,
        ] {
            *group = HudVisibility::Always;
        }
    }
    if let Some(scale) = forced.scale {
        interface.hud_scale = scale;
    }
    if let Some(opacity) = forced.opacity {
        interface.hud_opacity = opacity;
    }
    interface.high_contrast_icons |= forced.contrast;
    interface.exact_bearing |= forced.bearing;
    if forced.crosshair && interface.aim_mark == Crosshair::Off {
        interface.aim_mark = Crosshair::Dot;
    }
}
