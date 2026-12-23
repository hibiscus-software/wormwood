/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Works the Gear screen by script, for captures and films: the game's
//! own keys are held still during a capture, and nobody moves the mouse.
//!
//! `WORMWOOD_GEAR_SCRIPT=<file>`: one command a line, `<frame> <command>`,
//! frames counted from the first one in game; `#` starts a comment.
//!
//! - `open`, `close`: the screen
//! - `give <ID>[:<finish>]`: the player takes a new item as the interact
//!   key would (a pack is put on, and the one worn before is
//!   put down)
//! - `shortcut <ID>`: give the first such item carried a Quick Use key,
//!   or take its key away
//! - `pointer <x> <y> [seconds]`: move the pointer there on the 1920 by
//!   1080 canvas, over that long
//! - `at <ID> <carried|ground> [seconds] [dx dy]`: move the pointer to the
//!   middle of the tile of the first such item carried or on the ground,
//!   or that far from it (the ground's items lie where they fell, so a
//!   script cannot know their cells)
//! - `down`, `up`: the left button; `click`, `rclick`, `dclick`: a press
//!   at the pointer
//! - `ctrl <0|1>`: hold or let go of Ctrl
//! - `rotate`: the rotate key; `wheel <notches>`: turn the wheel
//! - `key <up|down|enter>`: the keys that work a menu

use bevy::prelude::*;

use crate::{
    app::{AppState, play_begun},
    inventory::{
        Definitions, Items,
        actions::{ActionId, commit},
        instance::{Holder, Location},
        storage::Ground,
    },
    player::Player,
    ui::gear::{Gear, GearInput, GearPuppet, GearSystems},
};

const ENV_VAR: &str = "WORMWOOD_GEAR_SCRIPT";

/// A command for the Gear screen, as written in a script.
#[derive(Message, Clone, Debug)]
pub struct GearCommand(pub String);

#[derive(Resource, Default)]
struct Script {
    lines: Vec<(u32, String)>,
    frame: u32,
}

/// The hand on the screen.
#[derive(Resource, Default)]
struct Hand {
    /// Whether the script has taken the pointer over.
    working: bool,
    at: Vec2,
    from: Vec2,
    to: Vec2,
    /// Seconds the move takes and has taken.
    over: f32,
    gone: f32,
    left: bool,
    ctrl: bool,
    /// A press to let go of on the next frame.
    tap: bool,
}

pub(super) fn build(app: &mut App) {
    app.add_message::<GearCommand>()
        .init_resource::<Hand>()
        .add_systems(
            Update,
            (read_script, obey)
                .chain()
                .before(GearSystems::Toggle)
                .run_if(in_state(AppState::InGame))
                // The script's frames are frames of play.
                .run_if(play_begun),
        );
    let Ok(path) = std::env::var(ENV_VAR) else {
        return;
    };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{ENV_VAR}: {err}"));
    let lines = text
        .lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .filter(|line| !line.is_empty())
        .map(|line| {
            let (frame, command) = line
                .split_once(char::is_whitespace)
                .unwrap_or_else(|| panic!("{ENV_VAR}: {line:?} is not <frame> <command>"));
            let frame = frame
                .parse()
                .unwrap_or_else(|_| panic!("{ENV_VAR}: {frame:?} is not a frame"));
            (frame, command.trim().to_owned())
        })
        .collect();
    app.insert_resource(Script { lines, frame: 0 });
}

fn read_script(script: Option<ResMut<Script>>, mut commands: MessageWriter<GearCommand>) {
    let Some(mut script) = script else {
        return;
    };
    script.frame += 1;
    let frame = script.frame;
    for (at, command) in &script.lines {
        if *at == frame {
            commands.write(GearCommand(command.clone()));
        }
    }
}

fn number(word: Option<&str>, command: &str) -> f32 {
    word.and_then(|word| word.parse().ok())
        .unwrap_or_else(|| panic!("gear script: {command:?} wants a number"))
}

#[allow(clippy::too_many_arguments)]
fn obey(
    time: Res<Time>,
    mut commands: MessageReader<GearCommand>,
    mut hand: ResMut<Hand>,
    mut gear: ResMut<Gear>,
    mut puppet: ResMut<GearPuppet>,
    mut items: ResMut<Items>,
    defs: Res<Definitions>,
    player: Single<(&Holder, &mut Ground), With<Player>>,
) {
    let (holder, mut ground) = player.into_inner();
    let mut input = GearInput::default();
    if hand.tap {
        hand.tap = false;
        hand.left = false;
        input.left_released = true;
    }
    for GearCommand(command) in commands.read() {
        let mut words = command.split_whitespace();
        match words.next() {
            Some("open") => gear.open = true,
            Some("close") => gear.open = false,
            Some("give") => {
                let entry = words.next().unwrap_or("");
                let (name, finish) = entry.split_once(':').unwrap_or((entry, "0"));
                let def = defs
                    .find(name)
                    .unwrap_or_else(|| panic!("gear script: there is no item {name}"));
                let finish = finish.parse().unwrap_or(0);
                let id = items.create(&defs, def, finish, Location::World);
                ground.admit(&items, &defs, id);
                // A pack is put on; the one worn before goes to the ground.
                let action = if defs.get(def).is_pack() {
                    ActionId::Equip
                } else {
                    ActionId::Take
                };
                if let Err(reject) = commit(&mut items, &defs, &mut ground, *holder, id, action) {
                    warn!("gear script: {command}: {}", reject.text());
                }
            }
            Some("shortcut") => {
                let name = words.next().unwrap_or("");
                let def = defs
                    .find(name)
                    .unwrap_or_else(|| panic!("gear script: there is no item {name}"));
                let carried = items
                    .iter()
                    .find(|item| item.def == def && items.carried(item.id, *holder))
                    .map(|item| item.id);
                match carried {
                    Some(id) => {
                        let done = commit(
                            &mut items,
                            &defs,
                            &mut ground,
                            *holder,
                            id,
                            ActionId::Shortcut,
                        );
                        if let Err(reject) = done {
                            warn!("gear script: {command}: {}", reject.text());
                        }
                    }
                    None => warn!("gear script: {command}: none is carried"),
                }
            }
            Some("pointer") => {
                hand.working = true;
                hand.from = hand.at;
                hand.to = Vec2::new(number(words.next(), command), number(words.next(), command));
                hand.over = words
                    .next()
                    .and_then(|word| word.parse().ok())
                    .unwrap_or(0.0);
                hand.gone = 0.0;
            }
            Some("at") => {
                let name = words.next().unwrap_or("");
                let carried = match words.next() {
                    Some("carried") => true,
                    Some("ground") => false,
                    _ => panic!("gear script: {command:?} wants carried or ground"),
                };
                let def = defs
                    .find(name)
                    .unwrap_or_else(|| panic!("gear script: there is no item {name}"));
                let middle = items
                    .iter()
                    .filter(|item| item.def == def && items.carried(item.id, *holder) == carried)
                    .find_map(|item| gear.tile_middle(item.id));
                let mut rest = words.map(|word| number(Some(word), command));
                let over = rest.next().unwrap_or(0.0);
                let offset = Vec2::new(rest.next().unwrap_or(0.0), rest.next().unwrap_or(0.0));
                match middle {
                    Some(middle) => {
                        hand.working = true;
                        hand.from = hand.at;
                        hand.to = middle + offset;
                        hand.over = over;
                        hand.gone = 0.0;
                    }
                    None => warn!("gear script: {command}: no such tile is drawn"),
                }
            }
            Some("down") => {
                hand.working = true;
                hand.left = true;
                input.left_pressed = true;
            }
            Some("up") => {
                hand.left = false;
                input.left_released = true;
            }
            Some(press @ ("click" | "dclick")) => {
                hand.working = true;
                hand.left = true;
                hand.tap = true;
                input.left_pressed = true;
                input.double = press == "dclick";
            }
            Some("rclick") => {
                hand.working = true;
                input.right_pressed = true;
            }
            Some("ctrl") => hand.ctrl = number(words.next(), command) != 0.0,
            Some("rotate") => input.rotate = true,
            Some("wheel") => input.wheel = number(words.next(), command),
            Some("key") => match words.next() {
                Some("up") => input.up = true,
                Some("down") => input.down = true,
                Some("enter") => input.accept = true,
                other => panic!("gear script: no key {other:?}"),
            },
            _ => panic!("gear script: unknown command {command:?}"),
        }
    }
    if !hand.working {
        return;
    }
    hand.gone += time.delta_secs();
    let through = if hand.over > 0.0 {
        (hand.gone / hand.over).clamp(0.0, 1.0)
    } else {
        1.0
    };
    // Eased, as a hand moves.
    let eased = through * through * (3.0 - 2.0 * through);
    hand.at = hand.from.lerp(hand.to, eased);
    input.pointer = Some(hand.at);
    input.left = hand.left;
    input.ctrl = hand.ctrl;
    puppet.0 = Some(input);
}
