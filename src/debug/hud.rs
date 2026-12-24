/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Example data for the parts of the HUD the game cannot feed yet, or
//! not where a picture is wanted: there are no weapons, and the aim
//! point is only owned while something is in reach.
//!
//! `WORMWOOD_HUD_EXAMPLE=<what>[,<what>...]` puts the examples of
//! `docs/ui/WORMWOOD_UI_V3.md` on the HUD for a run: `weapon` (24 of 30,
//! auto), `low` (6 of 30, semi) or `empty` (0 of 30, safe), and at the
//! aim point, while the game has nothing there itself, `prompt`
//! ("[F] Take gauze"), `offers=<n>` (the selector with n lines, which
//! the wheel moves), `work` (the ring), `refusal` or `result`; `longkey`
//! gives the example's keycap a long name.
//!
//! The same variable puts interface settings on for the run, whatever the
//! settings file says: `always` (every group all the time), `scale=<n>`,
//! `opacity=<n>`, `contrast`, `bearing`, `crosshair`,
//! `mark=off|dot|cross|both`, `placement=below|above|offset`,
//! `condition=contextual|full|off`, `hud=off`, `prompts=off` and `gate`
//! (the shifter with the HUD off). They are set as the game is entered,
//! after the HUD was first built, so a new scale is seen to rebuild it.
//! Applying settings in the menu during such a run saves them.

use bevy::prelude::*;

use crate::{
    app::AppState,
    core::{Crosshair, HudVisibility, InteractionPlacement, Settings, VehicleCondition},
    input::Actions,
    ui::hud::{
        aim::{AimExample, HudAim, Owner},
        selector::{Line, Offers},
        weapon::{FireMode, HudWeapon, Weapon},
    },
};

/// The selector's example lines; the third cannot be done.
const EXAMPLE_LINES: [&str; 8] = [
    "Open",
    "Get in",
    "Fit front left wheel",
    "Place jack",
    "Pour petrol",
    "Siphon petrol",
    "Drain coolant",
    "Put down",
];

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
    mark: Option<Crosshair>,
    placement: Option<InteractionPlacement>,
    condition: Option<VehicleCondition>,
    hud_off: bool,
    prompts_off: bool,
    gate: bool,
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
    let mut example: Option<HudAim> = None;
    let mut key = KeyCode::KeyF;
    let offers = |count: usize| Offers {
        key: KeyCode::KeyF,
        lines: (0..count.max(1))
            .map(|line| Line {
                text: if count == 1 {
                    "Take gauze".to_owned()
                } else {
                    EXAMPLE_LINES[line % EXAMPLE_LINES.len()].to_owned()
                },
                blocked: (line == 2).then(|| "Needs a wheel wrench".to_owned()),
            })
            .collect(),
        highlight: 0,
    };
    let aim = |owner: Owner| HudAim {
        target: matches!(owner, Owner::Offer(_)),
        owner,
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
            ("prompt", "") => example = Some(aim(Owner::Offer(offers(1)))),
            ("offers", count) => {
                example = Some(aim(Owner::Offer(offers(number(count) as usize))));
            }
            ("work", "") => {
                example = Some(aim(Owner::Work {
                    share: Some(0.6),
                    label: "Fitting battery".into(),
                }));
            }
            ("refusal", "") => example = Some(aim(Owner::Refusal("Needs a wrench set".into()))),
            ("result", "") => example = Some(aim(Owner::Result("Battery fitted".into()))),
            ("longkey", "") => key = KeyCode::Backspace,
            ("mark", style) => {
                forced.mark = Some(match style {
                    "off" => Crosshair::Off,
                    "dot" => Crosshair::Dot,
                    "cross" => Crosshair::Cross,
                    "both" => Crosshair::DotCross,
                    _ => panic!("{ENV_VAR}: mark is off, dot, cross or both, got {style:?}"),
                });
            }
            ("placement", place) => {
                forced.placement = Some(match place {
                    "below" => InteractionPlacement::Below,
                    "above" => InteractionPlacement::Above,
                    "offset" => InteractionPlacement::Offset,
                    _ => panic!("{ENV_VAR}: placement is below, above or offset, got {place:?}"),
                });
            }
            ("condition", how) => {
                forced.condition = Some(match how {
                    "contextual" => VehicleCondition::Contextual,
                    "full" => VehicleCondition::Full,
                    "off" => VehicleCondition::Off,
                    _ => panic!("{ENV_VAR}: condition is contextual, full or off, got {how:?}"),
                });
            }
            ("hud", "off") => forced.hud_off = true,
            ("prompts", "off") => forced.prompts_off = true,
            ("gate", "") => forced.gate = true,
            ("always", "") => forced.always = true,
            ("contrast", "") => forced.contrast = true,
            ("bearing", "") => forced.bearing = true,
            ("crosshair", "") => forced.crosshair = true,
            ("scale", value) => forced.scale = Some(number(value)),
            ("opacity", value) => forced.opacity = Some(number(value)),
            _ => panic!(
                "{ENV_VAR} takes weapon, low, empty, prompt, offers=<n>, work, refusal, \
                 result, longkey, always, contrast, bearing, crosshair, mark=<style>, \
                 placement=<where>, condition=<how>, hud=off, prompts=off, gate, scale=<n> \
                 and opacity=<n>, got {what:?}"
            ),
        }
    }
    info!("HUD examples: {wanted}");
    if let Some(mut example) = example {
        if let Owner::Offer(offers) = &mut example.owner {
            offers.key = key;
        }
        app.insert_resource(AimExample(example))
            .add_systems(Update, scroll_example);
    }
    app.insert_resource(forced)
        .add_systems(OnEnter(AppState::InGame), force);
}

/// The wheel moves the example selector's highlight, a line a notch.
fn scroll_example(actions: Res<Actions>, mut example: ResMut<AimExample>) {
    if actions.scroll == 0.0 {
        return;
    }
    if let Owner::Offer(offers) = &mut example.0.owner {
        let last = offers.lines.len().saturating_sub(1) as i64;
        let moved = offers.highlight as i64 - actions.scroll.round() as i64;
        offers.highlight = moved.clamp(0, last) as usize;
    }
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
    if let Some(mark) = forced.mark {
        interface.aim_mark = mark;
    }
    if let Some(placement) = forced.placement {
        interface.interaction_placement = placement;
    }
    if let Some(condition) = forced.condition {
        interface.vehicle_condition = condition;
    }
    if forced.hud_off {
        interface.show_hud = false;
    }
    if forced.prompts_off {
        interface.interaction_prompts = false;
    }
    interface.shifter_with_hud_off |= forced.gate;
}
