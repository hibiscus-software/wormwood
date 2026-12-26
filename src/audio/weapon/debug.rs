/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Weapon tab's Audio section (F4): the last sounds the weapons
//! played (ID, take, gain, delay, distance), how many voices are alive,
//! a button for each sound in the list, and a shot heard from a chosen
//! distance in front of the listener, with nothing fired.

use bevy::prelude::*;
use bevy_mod_imgui::ImguiContext;
use imgui::{TreeNodeFlags, Ui};

use crate::{
    audio::{
        engine::Ear,
        vehicle::cabin::{Cabs, OPEN_HZ},
        weather::foliage::Trees,
    },
    debug::panel::{self, PanelSystems},
    input::OpenPanel,
    inventory::{Definitions, Items},
    player::interact::PLAYER_HOLDER,
    render::MainCamera,
    weapon::TabDrawn,
};

use super::{
    WeaponAudio,
    book::{Ask, Book, Group},
    data::Cue,
    shot::{self, Heard, sounds_of},
    voices::Samples,
};

/// The distances the tester fires from, metres.
const DISTANCES: [f32; 5] = [50.0, 150.0, 400.0, 800.0, 1_500.0];
/// Buttons of the list in a row.
const IN_A_ROW: usize = 8;

/// What the section keeps between frames.
#[derive(Resource, Default)]
struct Bench {
    suppressed: bool,
}

/// What was clicked.
enum Click {
    Sound(String),
    Shot(f32),
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Bench>()
        .add_systems(Update, draw.in_set(PanelSystems::Tabs).after(TabDrawn));
}

fn decibels(amplitude: f32) -> f32 {
    20.0 * amplitude.max(1e-6).log10()
}

fn widgets(
    ui: &Ui,
    tuning: &WeaponAudio,
    samples: &Samples,
    book: &Book,
    bench: &mut Bench,
) -> Option<Click> {
    let mut clicked = None;
    ui.text(format!(
        "Voices alive {} of {}   waiting for their moment {}   found no room {}",
        book.alive().len(),
        tuning.mix.max_voices,
        book.waiting(),
        book.dropped
    ));
    if samples.missing.is_empty() {
        ui.text_disabled("Every sound in the list is built.");
    } else {
        ui.text_wrapped(format!(
            "Not built, counted as the list has them and not played: {}",
            samples.missing.join(", ")
        ));
    }
    let waiting: Vec<&str> = Cue::WAITING.iter().map(|(message, _)| *message).collect();
    ui.text_disabled(format!("Waiting for messages: {}", waiting.join(", ")));

    ui.separator();
    ui.text("Last played");
    if book.log.is_empty() {
        ui.text_disabled("Nothing yet");
    }
    for line in book.log.iter().rev() {
        ui.text(format!(
            "{:<5} take {:<2} {:>6.1} dB   {:>5.3} s late   {:>6.1} m",
            line.id,
            line.take + 1,
            decibels(line.gain),
            line.delay,
            line.distance
        ));
    }

    ui.separator();
    ui.text("Play one");
    let mut ids: Vec<&String> = tuning.sounds.keys().collect();
    ids.sort_unstable();
    for (index, id) in ids.into_iter().enumerate() {
        if index % IN_A_ROW != 0 {
            ui.same_line();
        }
        if ui.button(id) {
            clicked = Some(Click::Sound(id.clone()));
        }
    }

    ui.separator();
    ui.text("Shot at distance, in front, nothing fired");
    ui.checkbox("Suppressed", &mut bench.suppressed);
    for distance in DISTANCES {
        ui.same_line();
        if ui.button(format!("{distance:.0} m")) {
            clicked = Some(Click::Shot(distance));
        }
    }
    clicked
}

#[allow(clippy::too_many_arguments)]
fn draw(
    mut context: NonSendMut<ImguiContext>,
    open: Res<OpenPanel>,
    time: Res<Time>,
    (tuning, samples): (Res<WeaponAudio>, Res<Samples>),
    (items, defs): (Res<Items>, Res<Definitions>),
    (ear, trees, cabs): (Res<Ear>, Trees, Cabs),
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut book: ResMut<Book>,
    mut bench: ResMut<Bench>,
) {
    let mut clicked = None;
    panel::tab(&mut context, &open, OpenPanel::Weapon, |ui| {
        if ui.collapsing_header("Audio", TreeNodeFlags::empty()) {
            clicked = widgets(ui, &tuning, &samples, &book, &mut bench);
        }
    });
    let now = time.elapsed_secs();
    match clicked {
        Some(Click::Sound(id)) => {
            let Some(sound) = tuning.sound(&id) else {
                return;
            };
            book.ask(
                now,
                Ask {
                    sound,
                    group: Group::Hand,
                    weapon: None,
                    at: None,
                    reference: tuning.mix.hand.reference_m,
                    gain: 1.0,
                    cutoff_hz: OPEN_HZ,
                    delay: 0.0,
                    distance: 0.0,
                    variation: tuning.mix.hand_variation,
                },
            );
        }
        Some(Click::Shot(distance)) => {
            let (Some(ear), Some(camera)) = (ear.0, camera.iter().next()) else {
                return;
            };
            // The weapon in the player's hands, or the first there is.
            let sounds = items
                .raised(PLAYER_HOLDER)
                .and_then(|(weapon, _)| sounds_of(&tuning, &items, &defs, weapon))
                .or_else(|| tuning.weapons.values().next());
            let Some(sounds) = sounds else {
                return;
            };
            let ahead = camera
                .forward()
                .as_vec3()
                .with_y(0.0)
                .normalize_or(Vec3::NEG_Z);
            let muzzle = ear + ahead * distance;
            let heard = Heard {
                weapon: None,
                muzzle,
                ear,
                suppressed: bench.suppressed,
                first: false,
                wooded: shot::wooded(&tuning.mix, trees.within(muzzle.xz(), tuning.mix.trunks_m)),
                through: cabs.heard(muzzle),
                held_back: 0.0,
                no_action: false,
            };
            for ask in shot::asks(&tuning, sounds, &heard) {
                book.ask(now, ask);
            }
        }
        None => {}
    }
}
