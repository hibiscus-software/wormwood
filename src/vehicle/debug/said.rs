/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the vehicles said: the messages of the powertrain, the cab, the
//! work on parts and the wear, kept as lines for the vehicle tab to show
//! as a log that scrolls. They are the messages the sounds of handoff V9
//! and the smoke of V10 will be made from, so the log shows that each is
//! sent when it should be.

use std::collections::VecDeque;

use bevy::prelude::*;
use imgui::Ui;

use crate::player::carry::{CarryEnded, CarryStarted};

use super::super::{
    controls::{
        HandbrakeReleased, HandbrakeSet, HornStarted, HornStopped, IgnitionTurned, IndicatorTick,
        SwitchClicked, TransferShifted, WiperPass,
    },
    parts::{
        JackLowered, JackRaised, PartFitted, PartRemoved, PartWorkEnded, PartWorkStarted,
        PourStarted, PourStopped, SiphonStarted, SiphonStopped, WheelOnHub,
    },
    powertrain::{Backfire, EngineStalled, EngineStarted, EngineStopped, GearChanged, GearGrind},
};

/// How many lines are kept.
const KEPT: usize = 200;

/// What a line is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Topic {
    Powertrain,
    Cab,
    Parts,
    Wear,
}

/// What was said, oldest first: when (seconds of the game's clock), what
/// about, and the line.
#[derive(Resource, Default)]
pub(super) struct Said(VecDeque<(f32, Topic, String)>);

impl Said {
    /// Keeps the newest lines and drops the oldest.
    pub(super) fn hear(&mut self, now: f32, topic: Topic, heard: Vec<String>) {
        self.0
            .extend(heard.into_iter().map(|line| (now, topic, line)));
        let over = self.0.len().saturating_sub(KEPT);
        self.0.drain(..over);
    }

    /// The lines as a log `lines` lines high: all of them, or those of
    /// one topic. It stays at the newest line unless it is scrolled back.
    pub(super) fn log(&self, ui: &Ui, id: &str, lines: f32, only: Option<Topic>) {
        let height = lines * ui.text_line_height_with_spacing();
        ui.child_window(id)
            .size([0.0, height])
            .border(true)
            .build(|| {
                let mut any = false;
                for (at, _, line) in self
                    .0
                    .iter()
                    .filter(|(_, topic, _)| only.is_none_or(|only| only == *topic))
                {
                    ui.text(format!("{at:>7.1} s  {line}"));
                    any = true;
                }
                if !any {
                    ui.text_disabled("nothing said yet");
                }
                if ui.scroll_y() >= ui.scroll_max_y() {
                    ui.set_scroll_here_y_with_ratio(1.0);
                }
            });
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Said>().add_systems(
        Update,
        (listen_to_powertrain, listen_to_cab, listen_to_parts).chain(),
    );
}

/// Keeps what the powertrain says.
#[allow(clippy::too_many_arguments)]
fn listen_to_powertrain(
    time: Res<Time>,
    mut said: ResMut<Said>,
    mut started: MessageReader<EngineStarted>,
    mut stopped: MessageReader<EngineStopped>,
    mut stalled: MessageReader<EngineStalled>,
    mut changed: MessageReader<GearChanged>,
    mut grind: MessageReader<GearGrind>,
    mut backfire: MessageReader<Backfire>,
) {
    let mut heard: Vec<String> = Vec::new();
    heard.extend(
        started
            .read()
            .map(|said| format!("{} started", said.vehicle)),
    );
    heard.extend(
        stopped
            .read()
            .map(|said| format!("{} stopped", said.vehicle)),
    );
    heard.extend(
        stalled
            .read()
            .map(|said| format!("{} stalled", said.vehicle)),
    );
    heard.extend(changed.read().map(|said| {
        format!(
            "{} gear {}, {} range, {}",
            said.vehicle,
            said.gear.name(),
            if said.low_range { "low" } else { "high" },
            if said.four_wheel_drive { "4WD" } else { "2WD" },
        )
    }));
    heard.extend(
        grind
            .read()
            .map(|said| format!("{} ground at {}", said.vehicle, said.gear.name())),
    );
    heard.extend(
        backfire
            .read()
            .map(|said| format!("{} backfired", said.vehicle)),
    );
    said.hear(time.elapsed_secs(), Topic::Powertrain, heard);
}

/// The readers of the messages of the work on parts and of carrying.
type PartsSaid<'w, 's> = (
    MessageReader<'w, 's, PartWorkStarted>,
    MessageReader<'w, 's, PartWorkEnded>,
    MessageReader<'w, 's, PartFitted>,
    MessageReader<'w, 's, PartRemoved>,
    MessageReader<'w, 's, JackRaised>,
    MessageReader<'w, 's, JackLowered>,
    MessageReader<'w, 's, WheelOnHub>,
    MessageReader<'w, 's, PourStarted>,
    MessageReader<'w, 's, PourStopped>,
    MessageReader<'w, 's, SiphonStarted>,
    MessageReader<'w, 's, SiphonStopped>,
    MessageReader<'w, 's, CarryStarted>,
    MessageReader<'w, 's, CarryEnded>,
);

/// Keeps what the work on parts and the carrying say (handoff V6), for
/// the sounds of handoff V9.
fn listen_to_parts(
    time: Res<Time>,
    mut said: ResMut<Said>,
    (
        mut began,
        mut ended,
        mut fitted,
        mut removed,
        mut raised,
        mut lowered,
        mut on_hub,
        mut pouring,
        mut poured,
        mut siphoning,
        mut siphoned,
        mut carried,
        mut put_down,
    ): PartsSaid,
) {
    let mut heard: Vec<String> = Vec::new();
    heard.extend(
        began
            .read()
            .map(|said| format!("{} work started: {:?}", said.vehicle, said.job)),
    );
    heard.extend(ended.read().map(|said| {
        format!(
            "{} work ended: {:?}, {}",
            said.vehicle,
            said.job,
            if said.done { "done" } else { "given up" }
        )
    }));
    heard.extend(
        fitted
            .read()
            .map(|said| format!("{} part fitted: slot {}", said.vehicle, said.slot)),
    );
    heard.extend(
        removed
            .read()
            .map(|said| format!("{} part removed: slot {}", said.vehicle, said.slot)),
    );
    heard.extend(
        raised
            .read()
            .map(|said| format!("{} jack raised: wheel {}", said.vehicle, said.wheel)),
    );
    heard.extend(
        lowered
            .read()
            .map(|said| format!("{} jack lowered: wheel {}", said.vehicle, said.wheel)),
    );
    heard.extend(
        on_hub
            .read()
            .map(|said| format!("{} wheel on hub: {}", said.vehicle, said.wheel)),
    );
    heard.extend(
        pouring
            .read()
            .map(|said| format!("{} pour started: {:?}", said.vehicle, said.job)),
    );
    heard.extend(
        poured
            .read()
            .map(|said| format!("{} pour stopped: {:?}", said.vehicle, said.job)),
    );
    heard.extend(
        siphoning
            .read()
            .map(|said| format!("{} siphon started: tank {}", said.vehicle, said.tank)),
    );
    heard.extend(
        siphoned
            .read()
            .map(|said| format!("{} siphon stopped: tank {}", said.vehicle, said.tank)),
    );
    heard.extend(
        carried
            .read()
            .map(|said| format!("carry started: {:?}", said.item)),
    );
    heard.extend(
        put_down
            .read()
            .map(|said| format!("carry ended: {:?}", said.item)),
    );
    said.hear(time.elapsed_secs(), Topic::Parts, heard);
}

/// The readers of the cab's messages.
type CabSaid<'w, 's> = (
    MessageReader<'w, 's, HornStarted>,
    MessageReader<'w, 's, HornStopped>,
    MessageReader<'w, 's, SwitchClicked>,
    MessageReader<'w, 's, IndicatorTick>,
    MessageReader<'w, 's, WiperPass>,
    MessageReader<'w, 's, HandbrakeSet>,
    MessageReader<'w, 's, HandbrakeReleased>,
    MessageReader<'w, 's, IgnitionTurned>,
    MessageReader<'w, 's, TransferShifted>,
);

/// Keeps what the cab says (handoff V5). The indicator's ticks and the
/// wipers' passes are counted, not listed: they would crowd everything
/// else out.
fn listen_to_cab(
    time: Res<Time>,
    mut said: ResMut<Said>,
    (
        mut horn_on,
        mut horn_off,
        mut clicked,
        mut ticks,
        mut passes,
        mut set,
        mut released,
        mut turned,
        mut shifted,
    ): CabSaid,
    mut counted: Local<(u32, u32)>,
) {
    let mut heard: Vec<String> = Vec::new();
    heard.extend(
        horn_on
            .read()
            .map(|said| format!("{} horn started", said.vehicle)),
    );
    heard.extend(
        horn_off
            .read()
            .map(|said| format!("{} horn stopped", said.vehicle)),
    );
    heard.extend(
        clicked
            .read()
            .map(|said| format!("{} switch clicked: {:?}", said.vehicle, said.control)),
    );
    heard.extend(
        set.read()
            .map(|said| format!("{} handbrake set", said.vehicle)),
    );
    heard.extend(
        released
            .read()
            .map(|said| format!("{} handbrake released", said.vehicle)),
    );
    heard.extend(
        turned
            .read()
            .map(|said| format!("{} ignition turned to {:?}", said.vehicle, said.to)),
    );
    heard.extend(shifted.read().map(|said| {
        format!(
            "{} transfer shifted: front axle {}, {} range",
            said.vehicle,
            if said.front_drive { "in" } else { "free" },
            if said.low_range { "low" } else { "high" },
        )
    }));
    let mut last = None;
    for tick in ticks.read().filter(|tick| tick.lit) {
        counted.0 += 1;
        last = Some(tick.vehicle);
    }
    for pass in passes.read().filter(|pass| pass.parked) {
        counted.1 += 1;
        last = Some(pass.vehicle);
    }
    if let Some(vehicle) = last {
        heard.push(format!(
            "{vehicle} indicator ticks {}, wiper sweeps {}",
            counted.0, counted.1
        ));
    }
    said.hear(time.elapsed_secs(), Topic::Cab, heard);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_lines_are_kept_in_order() {
        let mut said = Said::default();
        said.hear(1.0, Topic::Wear, vec!["first".into()]);
        said.hear(2.0, Topic::Cab, Vec::new());
        assert_eq!(said.0.len(), 1);
        let many = (0..KEPT + 5).map(|at| format!("line {at}")).collect();
        said.hear(3.0, Topic::Powertrain, many);
        assert_eq!(said.0.len(), KEPT);
        assert_eq!(said.0.front().unwrap().2, "line 5");
        assert_eq!(said.0.back().unwrap().2, format!("line {}", KEPT + 4));
    }
}
