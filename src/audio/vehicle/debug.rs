/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Vehicle tab's Sound page (F4): every loop of the nearest vehicle
//! with its gain and pitch as they are now, how far inside its cab the
//! listener is, solo and mute for each sound, a button to fire each
//! one-shot, and how many voices play.

use std::collections::BTreeSet;

use bevy::prelude::*;
use imgui::{TreeNodeFlags, Ui};

use crate::vehicle::VehicleDef;

use super::{Layer, Loop, Sounding};

/// What the page shows and asks for.
#[derive(Resource, Clone, Debug, Default)]
pub struct Desk {
    /// The loops of the last frame, kept while the page is looked at.
    pub layers: Vec<Loop>,
    /// The page is open: keep [`Desk::layers`].
    pub watching: bool,
    /// Sound IDs: with any soloed only those are heard, and a muted one
    /// never is.
    pub solo: BTreeSet<&'static str>,
    pub mute: BTreeSet<&'static str>,
    /// One-shots to fire: the vehicle and the use's name (`AudioDef::shots`).
    pub fire: Vec<(Entity, String)>,
    /// Voices playing, loops and one-shots, of every vehicle.
    pub voices: usize,
}

impl Desk {
    pub fn audible(&self, id: &str) -> bool {
        !self.mute.contains(id) && (self.solo.is_empty() || self.solo.contains(id))
    }
}

fn layer_name(layer: Layer) -> String {
    match layer {
        Layer::Engine(index) => format!("engine {index}"),
        Layer::Overrun => "overrun".into(),
        Layer::Exhaust(index) => format!("exhaust {index}"),
        Layer::ExhaustOverrun => "exhaust overrun".into(),
        Layer::StarterStrong => "starter".into(),
        Layer::StarterWeak => "starter, weak".into(),
        Layer::Tyre { axle, .. } => format!("tyres, axle {axle}"),
        Layer::Squeal => "brake squeal".into(),
        Layer::Rattle => "rattle".into(),
        Layer::Canvas => "canvas".into(),
        Layer::Held(held) => format!("{held:?}"),
    }
}

fn toggle(set: &mut BTreeSet<&'static str>, id: &'static str, on: bool) {
    if on {
        set.insert(id);
    } else {
        set.remove(id);
    }
}

/// The Sound page, for the vehicle nearest the camera.
pub fn page(
    ui: &Ui,
    desk: &mut Desk,
    vehicle: Entity,
    def: &VehicleDef,
    sounding: Option<&Sounding>,
) {
    desk.watching = true;
    let Some(audio) = &def.audio else {
        ui.text_disabled("The nearest vehicle has no audio block and is silent.");
        return;
    };
    ui.text(format!("Voices playing, all vehicles: {}", desk.voices));
    if let Some(sounding) = sounding {
        ui.text(format!(
            "Inside {:.2}   cab open {:.2}   distance {:.1} m   engine loops {:.2}",
            sounding.inside, sounding.open, sounding.distance, sounding.alive
        ));
    }
    if !(desk.solo.is_empty() && desk.mute.is_empty()) {
        ui.same_line();
        if ui.button("Clear solo and mute") {
            desk.solo.clear();
            desk.mute.clear();
        }
    }

    if ui.collapsing_header("Loops playing", TreeNodeFlags::DEFAULT_OPEN) {
        let playing: Vec<Loop> = desk
            .layers
            .iter()
            .filter(|playing| playing.vehicle == vehicle)
            .copied()
            .collect();
        if playing.is_empty() {
            ui.text_disabled("None");
        }
        for playing in playing {
            let id = playing.sound.id;
            let _id = ui.push_id(format!("{:?}", playing.layer));
            let mut solo = desk.solo.contains(id);
            if ui.checkbox("S", &mut solo) {
                toggle(&mut desk.solo, id, solo);
            }
            ui.same_line();
            let mut mute = desk.mute.contains(id);
            if ui.checkbox("M", &mut mute) {
                toggle(&mut desk.mute, id, mute);
            }
            ui.same_line();
            ui.text(format!(
                "{id}  {:<18} gain {:>6.1} dB  pitch {:.3}  low-pass {:>5.0} Hz",
                layer_name(playing.layer),
                20.0 * playing.gain.max(1e-6).log10(),
                playing.pitch,
                playing.cutoff_hz,
            ));
        }
    }

    if ui.collapsing_header("Solo and mute by sound", TreeNodeFlags::empty()) {
        for id in audio.sounds() {
            let id = crate::audio::engine::Sound::named(&audio.folder, id).id;
            let _id = ui.push_id(id);
            let mut solo = desk.solo.contains(id);
            if ui.checkbox("S", &mut solo) {
                toggle(&mut desk.solo, id, solo);
            }
            ui.same_line();
            let mut mute = desk.mute.contains(id);
            if ui.checkbox("M", &mut mute) {
                toggle(&mut desk.mute, id, mute);
            }
            ui.same_line();
            ui.text(id);
        }
    }

    if ui.collapsing_header("One-shots", TreeNodeFlags::DEFAULT_OPEN) {
        for (index, (name, shot)) in audio.shots().into_iter().enumerate() {
            if index % 3 != 0 {
                ui.same_line();
            }
            if ui.button(format!("{} {name}", shot.sound)) {
                desk.fire.push((vehicle, name));
            }
        }
    }
}
