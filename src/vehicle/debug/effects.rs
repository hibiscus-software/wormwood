/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Vehicle tab's Effects page (handoff V10): each effect on or off
//! with how strong it is now and how many quads it has, the states the
//! effects can be held in whatever the vehicle is doing, and the named
//! strengths of the nearest vehicle's `effects` block.

use bevy::{ecs::system::SystemParam, prelude::*};
use imgui::{TreeNodeFlags, Ui};

use crate::{
    vehicle::{
        definition::{VehicleDef, effects::EffectsDef},
        effects::{Forced, Kind, Scene, Switches, VehicleEffects},
    },
    world::terrain::Surface,
};

/// What the page reads and sets.
#[derive(SystemParam)]
pub struct Page<'w> {
    switches: ResMut<'w, Switches>,
    forced: ResMut<'w, Forced>,
    effects: Res<'w, VehicleEffects>,
    scene: Res<'w, Scene>,
}

const GROUNDS: [Surface; 6] = [
    Surface::Tarmac,
    Surface::Gravel,
    Surface::Grass,
    Surface::Mud,
    Surface::Sand,
    Surface::Water,
];

/// The strengths of a block that only an eye can set, by name, as the
/// data file has them.
pub fn strengths(block: &EffectsDef) -> Vec<(&'static str, String)> {
    let (exhaust, glow, beam, glass) = (&block.exhaust, &block.glow, &block.beam, &block.glass);
    vec![
        ("exhaust.haze.alpha", format!("{:.3}", exhaust.haze.alpha)),
        (
            "exhaust.vapour.alpha",
            format!("{:.2}", exhaust.vapour.alpha),
        ),
        ("exhaust.smoke.alpha", format!("{:.2}", exhaust.smoke.alpha)),
        ("exhaust.puff.alpha", format!("{:.2}", exhaust.puff.alpha)),
        (
            "exhaust.backfire.brightness",
            exhaust
                .backfire
                .map_or("none".into(), |fire| format!("{:.1}", fire.brightness)),
        ),
        (
            "exhaust.backfire.lumens",
            exhaust
                .backfire
                .map_or("none".into(), |fire| format!("{:.0}", fire.lumens)),
        ),
        ("exhaust.fuel.alpha", format!("{:.2}", exhaust.fuel.alpha)),
        ("steam.look.alpha", format!("{:.2}", block.steam.look.alpha)),
        ("steam.rate", format!("{:.0} /s", block.steam.rate)),
        (
            "leaks.stain_alpha",
            format!("{:.2}", block.leaks.stain_alpha),
        ),
        ("wheels.throw", format!("{:.2}", block.wheels.throw)),
        ("wheels.follow", format!("{:.2}", block.wheels.follow)),
        (
            "wheels.skid_alpha",
            format!("{:.2}", block.wheels.skid_alpha),
        ),
        (
            "glow.dipped.brightness",
            format!("{:.1}", glow.dipped.brightness),
        ),
        (
            "glow.main.brightness",
            format!("{:.1}", glow.main.brightness),
        ),
        (
            "glow.tail.brightness",
            format!("{:.1}", glow.tail.brightness),
        ),
        (
            "glow.brake.brightness",
            format!("{:.1}", glow.brake.brightness),
        ),
        (
            "glow.turn.brightness",
            format!("{:.1}", glow.turn.brightness),
        ),
        ("glow.day", format!("{:.2}", glow.day)),
        ("glow.least_mrad", format!("{:.1}", glow.least_mrad)),
        ("beam.brightness", format!("{:.2}", beam.brightness)),
        ("beam.main_more", format!("{:.1}", beam.main_more)),
        ("beam.day", format!("{:.2}", beam.day)),
        ("beam.fog_share", format!("{:.2}", beam.fog_share)),
        ("beam.rain_share", format!("{:.2}", beam.rain_share)),
        ("beam.dust_share", format!("{:.2}", beam.dust_share)),
        ("glass.alpha", format!("{:.2}", glass.alpha)),
        ("glass.film_alpha", format!("{:.2}", glass.film_alpha)),
        ("glass.drops_m2", format!("{:.0}", glass.drops_m2)),
    ]
}

fn held(ui: &Ui, label: &str, value: &mut Option<f32>, (most, at_first): (f32, f32), format: &str) {
    let mut on = value.is_some();
    if ui.checkbox(label, &mut on) {
        *value = on.then_some(at_first);
    }
    if let Some(value) = value {
        ui.same_line();
        ui.set_next_item_width(160.0);
        ui.slider_config(format!("##{label}"), 0.0, most)
            .display_format(format)
            .build(value);
    }
}

pub(super) fn page(ui: &Ui, page: &mut Page, def: Option<&VehicleDef>) {
    let effects = &*page.effects;
    ui.text(format!(
        "{} within reach, each making {:.0} %. Quads: {} of {} added, {} of {} lit.",
        page.scene.within,
        page.scene.scale * 100.0,
        effects.glow.live().len(),
        effects.glow.most(),
        effects.dust.live().len(),
        effects.dust.most(),
    ));

    if ui.collapsing_header("Hold a state (every vehicle)", TreeNodeFlags::DEFAULT_OPEN) {
        // Written only when something is changed.
        let mut forced = *page.forced;
        ui.checkbox("Cold engine", &mut forced.cold);
        held(ui, "Smoke", &mut forced.smoke, (1.0, 1.0), "%.2f");
        held(ui, "Steam", &mut forced.steam, (1.0, 1.0), "%.2f");
        ui.checkbox("Coolant leak", &mut forced.leaks[0]);
        ui.same_line();
        ui.checkbox("Oil leak", &mut forced.leaks[1]);
        ui.same_line();
        ui.checkbox("Fuel leak", &mut forced.leaks[2]);
        let mut ground = forced.ground.is_some();
        if ui.checkbox("Ground under the wheels", &mut ground) {
            forced.ground = ground.then_some((Surface::Gravel, 0.0));
        }
        if let Some((surface, wetness)) = &mut forced.ground {
            for (index, kind) in GROUNDS.into_iter().enumerate() {
                if index > 0 {
                    ui.same_line();
                }
                if ui.radio_button_bool(kind.name(), *surface == kind) {
                    *surface = kind;
                }
            }
            ui.set_next_item_width(160.0);
            ui.slider_config("Wetness", 0.0, 1.0)
                .display_format("%.2f")
                .build(wetness);
        }
        held(
            ui,
            "Rain on the glass",
            &mut forced.rain,
            (60.0, 10.0),
            "%.1f mm/h",
        );
        // Nothing switches these yet: their glow and beams only.
        ui.checkbox("Fog lamps", &mut forced.fog);
        ui.same_line();
        ui.checkbox("Spot lamps", &mut forced.spot);
        if ui.button("Let go of everything") {
            forced = Forced::default();
        }
        if forced != *page.forced {
            *page.forced = forced;
        }
    }

    if ui.collapsing_header("Effects", TreeNodeFlags::DEFAULT_OPEN) {
        let live = effects.live();
        let mut switches = *page.switches;
        if ui.small_button("All on") {
            switches = Switches::default();
        }
        ui.same_line();
        if ui.small_button("All off") {
            switches = Switches([false; Kind::COUNT]);
        }
        if let Some(_table) = ui.begin_table("vehicle effects", 4) {
            ui.table_setup_column("Effect");
            ui.table_setup_column("Strength");
            ui.table_setup_column("Quads");
            ui.table_setup_column("Asked");
            ui.table_headers_row();
            for kind in Kind::ALL {
                ui.table_next_row();
                ui.table_next_column();
                ui.checkbox(kind.name(), &mut switches.0[kind.index()]);
                ui.table_next_column();
                ui.text(format!("{:.2}", effects.asked.strength[kind.index()]));
                ui.table_next_column();
                ui.text(format!("{}", live[kind.index()]));
                ui.table_next_column();
                ui.text(format!("{}", effects.asked.of(kind)));
            }
        }
        if switches != *page.switches {
            *page.switches = switches;
        }
    }

    if ui.collapsing_header("Named strengths", TreeNodeFlags::empty()) {
        match def.and_then(|def| def.effects.as_ref().map(|block| (def, block))) {
            Some((def, block)) => {
                ui.text_disabled(format!(
                    "The `effects` block of assets/data/vehicles/{}.ron",
                    def.id
                ));
                for (name, value) in strengths(block) {
                    ui.text(format!("{name}: {value}"));
                }
            }
            None => ui.text_disabled("The nearest vehicle has no effects block"),
        }
    }
}
