/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Weapon tab's heat, wear and fouling (handoff W6): the three
//! temperatures of the weapon in the hands, its fouling and the
//! condition of each part that wears, each to be set by hand, and what
//! they make of a shot. "Clean" and "Repair" stand in for the cleaning
//! and the repair that are to come as things the player does with
//! items. Drawn under the tab's own widgets (`weapon::debug`).

use bevy::prelude::*;
use bevy_mod_imgui::ImguiContext;
use imgui::{SliderFlags, TreeNodeFlags, Ui};

use super::{
    heat::Air,
    wear::{self, Fitted, Kept, WearTuning},
};
use crate::{
    debug::panel::{self, PanelSystems},
    input::OpenPanel,
    inventory::{
        Definitions, Items,
        instance::{Holder, ItemId},
    },
    player::Player,
    weather::WeatherState,
};

/// The coldest and the hottest a body can be set to, degrees C.
const SET_C: (f32, f32) = (-30.0, 800.0);

/// One thing the widgets ask for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Set {
    Barrel(f32),
    Handguard(f32),
    Device(f32),
    Fouling(f32),
    Condition(ItemId, f32),
    /// Fouling to nothing.
    Clean,
    /// Every part that wears to 100.
    Repair,
}

/// A slider, and what it was moved to.
fn slider(ui: &Ui, name: &str, (least, most): (f32, f32), now: f32, format: &str) -> Option<f32> {
    let mut to = now;
    ui.slider_config(name, least, most)
        .display_format(format)
        .flags(SliderFlags::ALWAYS_CLAMP)
        .build(&mut to)
        .then_some(to)
}

/// The widgets for a weapon, and what was asked for among them.
fn widgets(
    ui: &Ui,
    items: &Items,
    defs: &Definitions,
    tuning: &WearTuning,
    kept: &Kept,
    air: &Air,
    weapon: ItemId,
) -> Option<Set> {
    let mut asked = None;
    let fitted = Fitted::of(items, defs, tuning, weapon);
    let worn = kept.get(weapon);
    let heat = worn.map(|worn| worn.heat);
    let barrel = heat.map_or(air.temperature, |heat| heat.barrel);
    let handguard = heat.map_or(air.temperature, |heat| heat.handguard);
    ui.text(format!(
        "air {:.1} C   wind {:.1} m/s   rain {:.1} mm/h",
        air.temperature, air.wind_ms, air.rain_mm_h
    ));
    if let Some(to) = slider(ui, "Barrel, C", SET_C, barrel, "%.0f") {
        asked = Some(Set::Barrel(to));
    }
    if let Some(to) = slider(ui, "Handguard, C", SET_C, handguard, "%.0f") {
        asked = Some(Set::Handguard(to));
    }
    if fitted.suppressor.or(fitted.muzzle).is_some() {
        let device = heat.and_then(|heat| heat.device).unwrap_or(air.temperature);
        let name = if fitted.suppressor.is_some() {
            "Suppressor, C"
        } else {
            "Muzzle device, C"
        };
        if let Some(to) = slider(ui, name, SET_C, device, "%.0f") {
            asked = Some(Set::Device(to));
        }
    }
    let of = &tuning.heat;
    let shoots = wear::shoots(items, defs, tuning, kept, weapon);
    ui.text(format!(
        "group x{:.2}   speed x{:.3}   wear x{:.1}   cook-off {:.1}% a second{}{}{}",
        shoots.group,
        shoots.speed,
        of.wear(barrel),
        of.cook_chance(barrel, 1.0) * 100.0,
        if of.smoke(barrel) > 0.0 {
            "   smokes"
        } else {
            ""
        },
        if of.glow(barrel) > 0.0 {
            "   glows"
        } else {
            ""
        },
        if of.ruined(barrel) { "   RUINED" } else { "" },
    ));
    ui.separator();
    let fouling = worn.map_or(0.0, |worn| worn.fouling);
    if let Some(to) = slider(ui, "Fouling", (0.0, 1.0), fouling, "%.3f") {
        asked = Some(Set::Fouling(to));
    }
    ui.same_line();
    if ui.button("Clean") {
        asked = Some(Set::Clean);
    }
    let parts = [
        fitted.barrel,
        fitted.upper,
        fitted.muzzle,
        fitted.suppressor,
        fitted.magazine,
    ];
    for (at, part) in parts.into_iter().flatten().enumerate() {
        let Some(item) = items.get(part) else {
            continue;
        };
        let _part = ui.push_id_usize(at);
        let name = format!("{}, condition", defs.get(item.def).label);
        if let Some(to) = slider(ui, &name, (0.0, 100.0), item.condition, "%.1f") {
            asked = Some(Set::Condition(part, to));
        }
    }
    if ui.button("Repair") {
        asked = Some(Set::Repair);
    }
    ui.same_line();
    ui.text_disabled("Clean and Repair stand in for items to come");
    if let Some(part) = wear::unfit(items, tuning, &fitted) {
        ui.text_colored(
            [1.0, 0.45, 0.3, 1.0],
            format!("{part:?} worn out: the weapon will not fire"),
        );
    }
    asked
}

fn draw(
    mut context: NonSendMut<ImguiContext>,
    open: Res<OpenPanel>,
    (mut items, defs): (ResMut<Items>, Res<Definitions>),
    (tuning, mut kept): (Res<WearTuning>, ResMut<Kept>),
    weather: Option<Res<WeatherState>>,
    holder: Single<&Holder, With<Player>>,
) {
    let weapon = items.raised(**holder).map(|(weapon, _)| weapon);
    let air = wear::air(weather.as_deref());
    let mut asked = None;
    panel::tab(&mut context, &open, OpenPanel::Weapon, |ui| {
        if !ui.collapsing_header("Heat, wear and fouling", TreeNodeFlags::DEFAULT_OPEN) {
            return;
        }
        match weapon {
            Some(weapon) => asked = widgets(ui, &items, &defs, &tuning, &kept, &air, weapon),
            None => ui.text_disabled("no weapon up in the hands (2 or 3 takes one up)"),
        }
    });
    let (Some(asked), Some(weapon)) = (asked, weapon) else {
        return;
    };
    let fitted = Fitted::of(&items, &defs, &tuning, weapon);
    let device = fitted.suppressor.or(fitted.muzzle).is_some();
    let worn = kept.of(weapon, air.temperature);
    worn.heat.fit(device, air.temperature);
    match asked {
        Set::Barrel(to) => worn.heat.barrel = to,
        Set::Handguard(to) => worn.heat.handguard = to,
        Set::Device(to) => worn.heat.device = Some(to),
        Set::Fouling(to) => worn.fouling = to,
        Set::Clean => worn.fouling = 0.0,
        Set::Condition(part, to) => items.set_condition(part, to),
        Set::Repair => {
            for part in [
                fitted.barrel,
                fitted.upper,
                fitted.muzzle,
                fitted.suppressor,
                fitted.magazine,
            ]
            .into_iter()
            .flatten()
            {
                items.set_condition(part, 100.0);
            }
        }
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Update,
        draw.in_set(PanelSystems::Tabs)
            .after(super::debug::TabDrawn),
    );
}
