/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Vitals tab of the debug panel (`debug::panel`): the health of
//! every zone, with widgets that hurt the chosen zone, make it bleed or
//! break it; hydration, energy and stamina, to set or refill; an extra
//! load in kilograms that is no item, for trying the bands; the load's
//! band and every multiplier in effect; and what is at work in the body,
//! with the time it has left.

use bevy::prelude::*;
use bevy_mod_imgui::ImguiContext;
use imgui::{SliderFlags, TreeNodeFlags, Ui};

use super::{
    Limits, VitalsRules,
    load::{Ballast, Burden},
    needs::{Boosts, Vitals},
    using::{Effects, Using, What},
};
use crate::{
    character::health::{Condition, Health, HealthRules, Zone},
    debug::panel::{self, PanelSystems},
    input::OpenPanel,
    inventory::{Definitions, defs::Lasting},
    player::Player,
};

/// The least and the most the chosen zone is hurt by at a click, and the
/// most extra load (kilograms).
const DAMAGE_LEAST: f32 = 5.0;
const DAMAGE_MOST: f32 = 200.0;
const BALLAST_MOST: f32 = 100.0;

/// `WORMWOOD_BALLAST=<kg>` starts the game with that much extra load, for
/// films of the load's bands.
const BALLAST_ENV_VAR: &str = "WORMWOOD_BALLAST";

/// What can be wrong with a zone, and what each is called.
const CONDITIONS: [(Condition, &str); 3] = [
    (Condition::LightBleed, "Light bleed"),
    (Condition::HeavyBleed, "Heavy bleed"),
    (Condition::Fracture, "Fracture"),
];

/// The zone the widgets work on, and what a click hurts it by.
struct Chosen {
    zone: usize,
    damage: f32,
}

impl Default for Chosen {
    fn default() -> Self {
        Self {
            zone: 0,
            damage: 10.0,
        }
    }
}

pub(super) fn build(app: &mut App) {
    let ballast = std::env::var(BALLAST_ENV_VAR)
        .ok()
        .and_then(|kilograms| kilograms.parse().ok())
        .unwrap_or(0.0);
    app.insert_resource(Ballast(ballast))
        .add_systems(Update, draw.in_set(PanelSystems::Tabs));
}

type Body<'a> = (
    &'a mut Health,
    &'a mut Vitals,
    &'a mut Effects,
    &'a Boosts,
    &'a Burden,
    &'a Limits,
    &'a Using,
);

/// The Vitals tab: the body's state, and the widgets that change it.
fn draw(
    mut context: NonSendMut<ImguiContext>,
    open: Res<OpenPanel>,
    (rules, vitals_rules): (Res<HealthRules>, Res<VitalsRules>),
    defs: Res<Definitions>,
    mut ballast: ResMut<Ballast>,
    mut chosen: Local<Chosen>,
    player: Option<Single<Body, With<Player>>>,
) {
    panel::tab(&mut context, &open, OpenPanel::Vitals, |ui| {
        let Some(mut player) = player else {
            ui.text_disabled("no player");
            extra_load(ui, &mut ballast);
            return;
        };
        let (health, vitals, effects, boosts, burden, limits, using) = &mut *player;
        let needs = vitals_rules.needs();
        // Whole again, with nothing at work.
        if ui.button("Make whole") {
            **health = Health::full(&rules);
            **vitals = Vitals::full(needs);
            effects.0.clear();
        }
        if ui.collapsing_header("Health", TreeNodeFlags::DEFAULT_OPEN) {
            zones(ui, &rules, health, &mut chosen);
            ui.separator();
            hurt(ui, &rules, health, &mut chosen);
        }
        if ui.collapsing_header("Needs", TreeNodeFlags::DEFAULT_OPEN) {
            let (to, _) = need(ui, "Hydration", vitals.hydration, needs.hydration.most);
            if let Some(to) = to {
                vitals.hydration = to;
            }
            let (to, _) = need(ui, "Energy", vitals.energy, needs.energy.most);
            if let Some(to) = to {
                vitals.energy = to;
            }
            let (to, filled) = need(ui, "Stamina", vitals.stamina, vitals.pool(needs, boosts));
            if let Some(to) = to {
                vitals.stamina = to;
            }
            // Filled, the body has its breath back.
            if filled {
                vitals.spent = false;
            }
            if vitals.spent {
                ui.text("Stamina is spent");
            }
        }
        if ui.collapsing_header("Load", TreeNodeFlags::DEFAULT_OPEN) {
            extra_load(ui, &mut ballast);
            load(ui, burden, limits, boosts);
        }
        if ui.collapsing_header("Effects", TreeNodeFlags::empty()) {
            at_work(ui, &defs, effects, using);
        }
    });
}

/// The health of every zone and what is wrong with it. A click on a zone
/// chooses it.
fn zones(ui: &Ui, rules: &HealthRules, health: &Health, chosen: &mut Chosen) {
    ui.columns(3, "zones", false);
    for heading in ["Zone", "Health", "Conditions"] {
        ui.text_disabled(heading);
        ui.next_column();
    }
    for (at, zone) in Zone::ALL.into_iter().enumerate() {
        if ui
            .selectable_config(zone.label())
            .selected(at == chosen.zone)
            .span_all_columns(true)
            .build()
        {
            chosen.zone = at;
        }
        ui.next_column();
        ui.text(format!(
            "{:.1} / {:.0}",
            health.zone(zone).health,
            rules.most(zone)
        ));
        ui.next_column();
        ui.text(wrong(health, zone));
        ui.next_column();
    }
    ui.columns(1, "zones", false);
    ui.text(format!(
        "Total {:.1} / {:.0}   in pain {}   numbed {}",
        health.total(),
        rules.most_in_all(),
        yes(health.hurts(rules)),
        yes(health.numbed),
    ));
}

/// What is wrong with a zone, in words.
fn wrong(health: &Health, zone: Zone) -> String {
    let mut all: Vec<String> = CONDITIONS
        .iter()
        .filter(|(condition, _)| health.has(zone, *condition))
        .map(|(_, name)| name.to_lowercase())
        .collect();
    if health.destroyed(zone) {
        all.push("destroyed".to_owned());
    }
    all.join(", ")
}

/// The widgets that hurt the chosen zone, make it bleed or break it.
fn hurt(ui: &Ui, rules: &HealthRules, health: &mut Mut<Health>, chosen: &mut Chosen) {
    let zone = Zone::ALL[chosen.zone];
    ui.text(format!("Chosen zone: {}", zone.label()));
    ui.slider_config("##damage", DAMAGE_LEAST, DAMAGE_MOST)
        .display_format("damage %.0f")
        .flags(SliderFlags::ALWAYS_CLAMP)
        .build(&mut chosen.damage);
    chosen.damage = chosen.damage.round();
    ui.same_line();
    if ui.button("Hurt it") {
        health.damage(rules, zone, chosen.damage);
    }
    for (condition, name) in CONDITIONS {
        let mut on = health.has(zone, condition);
        if ui.checkbox(name, &mut on) {
            health.set(zone, condition, on);
        }
        ui.same_line();
    }
    // The chosen zone loses what is wrong with it.
    if ui.button("Clear all three") {
        for (condition, _) in CONDITIONS {
            health.set(zone, condition, false);
        }
    }
}

/// A need's slider, from nothing to `most`, with a button that fills it.
/// Says what the need is to be, if it was changed, and whether it was
/// filled.
fn need(ui: &Ui, name: &str, now: f32, most: f32) -> (Option<f32>, bool) {
    let _id = ui.push_id(name);
    let mut to = now;
    let moved = ui
        .slider_config(name, 0.0, most)
        .display_format(format!("%.1f / {most:.0}"))
        .flags(SliderFlags::ALWAYS_CLAMP)
        .build(&mut to);
    ui.same_line();
    if ui.button("Fill") {
        return (Some(most), true);
    }
    (moved.then_some(to), false)
}

/// The extra load's slider, with a button that takes it all off.
fn extra_load(ui: &Ui, ballast: &mut ResMut<Ballast>) {
    let mut kilograms = ballast.0;
    let moved = ui
        .slider_config("Extra load", 0.0, BALLAST_MOST)
        .display_format("%.0f kg")
        .flags(SliderFlags::ALWAYS_CLAMP)
        .build(&mut kilograms);
    ui.same_line();
    if ui.button("None") {
        ballast.0 = 0.0;
    } else if moved {
        ballast.0 = kilograms.round();
    }
}

/// The load's band and every multiplier in effect.
fn load(ui: &Ui, burden: &Burden, limits: &Limits, boosts: &Boosts) {
    ui.text(format!(
        "Load {:.1} kg: {}   soft {:.0} kg, hard {:.0} kg",
        burden.weight,
        burden.band.label(),
        burden.soft,
        burden.hard
    ));
    ui.text(format!(
        "speed x{:.2}   walk x{:.2}   sprint x{:.2}   jump x{:.2}",
        limits.speed, limits.walk, limits.sprint, limits.jump
    ));
    ui.text(format!(
        "may sprint {}   may jump {}",
        yes(limits.can_sprint),
        yes(limits.can_jump)
    ));
    ui.text(format!(
        "stamina recovery x{:.2} by load, x{:.2} by effects",
        burden.recovery, boosts.recovery
    ));
    ui.text(format!(
        "sprint drain x{:.2}   walking drains {:.1}/s",
        burden.sprint_drain, burden.walk_drain
    ));
    ui.text(format!(
        "stamina pool {:+.0}   weight limits {:+.0} kg",
        boosts.pool, boosts.limits
    ));
}

/// What is at work in the body, with the time it has left.
fn at_work(ui: &Ui, defs: &Definitions, effects: &Effects, using: &Using) {
    if let Some(using) = using.0 {
        ui.text(format!(
            "Using an item: {:.1} of {:.1} s",
            using.done, using.seconds
        ));
    }
    for active in &effects.0 {
        let from = &defs.get(active.from).label;
        let what = match active.what {
            What::Lasting(what) => lasting(what),
            What::Change { hydration, energy } => {
                format!("hydration {hydration:+.0}, energy {energy:+.0}")
            }
        };
        if active.wait > 0.0 {
            ui.text(format!("{from}: {what}, in {:.0} s", active.wait));
        } else {
            ui.text(format!("{from}: {what}, {:.0} s left", active.left));
        }
    }
    if effects.0.is_empty() {
        ui.text_disabled("nothing at work");
    }
}

fn yes(on: bool) -> &'static str {
    if on { "yes" } else { "no" }
}

fn lasting(what: Lasting) -> String {
    match what {
        Lasting::NoPain => "no pain".to_owned(),
        Lasting::StaminaRecovery(times) => format!("stamina recovery x{times:.2}"),
        Lasting::StaminaPool(more) => format!("stamina pool {more:+.0}"),
        Lasting::CarryLimit(more) => format!("weight limits {more:+.0} kg"),
    }
}
