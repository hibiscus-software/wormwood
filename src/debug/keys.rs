/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Scripted key presses, to drive the menus in a capture.
//!
//! `WORMWOOD_CAPTURE_KEYS=<key>@<frame>[,<key>@<frame>...]` presses each
//! key for one frame, at a frame counted from the first one in game (so
//! the time the world takes to load does not matter). The keys are `esc`,
//! `enter`, `space`, `up`, `down`, `left`, `right`, `f1` and single
//! letters. The menus read the keyboard itself, so they see these as they
//! would see a hand; the game's own actions are held still during a
//! capture and do not.

use bevy::{input::InputSystems, prelude::*};

use crate::{
    app::{AppState, play_begun},
    ui::menus::MenuKeys,
};

const ENV_VAR: &str = "WORMWOOD_CAPTURE_KEYS";

#[derive(Resource)]
struct ScriptedKeys {
    presses: Vec<(u32, KeyCode)>,
    frame: u32,
}

fn key_named(name: &str) -> Option<KeyCode> {
    Some(match name {
        "esc" => KeyCode::Escape,
        "enter" => KeyCode::Enter,
        "space" => KeyCode::Space,
        "up" => KeyCode::ArrowUp,
        "down" => KeyCode::ArrowDown,
        "left" => KeyCode::ArrowLeft,
        "right" => KeyCode::ArrowRight,
        "f1" => KeyCode::F1,
        "a" => KeyCode::KeyA,
        "e" => KeyCode::KeyE,
        "f" => KeyCode::KeyF,
        "q" => KeyCode::KeyQ,
        "s" => KeyCode::KeyS,
        "z" => KeyCode::KeyZ,
        _ => return None,
    })
}

fn parse(script: &str) -> Result<Vec<(u32, KeyCode)>, String> {
    script
        .split(',')
        .map(|press| {
            let (name, frame) = press
                .trim()
                .split_once('@')
                .ok_or_else(|| format!("{press:?} is not <key>@<frame>"))?;
            let key = key_named(name).ok_or_else(|| format!("no key called {name:?}"))?;
            let frame = frame
                .parse::<u32>()
                .map_err(|_| format!("{frame:?} is not a frame"))?;
            Ok((frame, key))
        })
        .collect()
}

pub(super) fn build(app: &mut App) {
    let Ok(script) = std::env::var(ENV_VAR) else {
        return;
    };
    let presses = parse(&script).unwrap_or_else(|err| panic!("{ENV_VAR}: {err}"));
    app.insert_resource(ScriptedKeys { presses, frame: 0 })
        .add_systems(
            PreUpdate,
            press
                .after(InputSystems)
                .before(MenuKeys)
                .run_if(in_state(AppState::InGame))
                // The script's frames are frames of play.
                .run_if(play_begun),
        );
}

fn press(mut keys: ResMut<ButtonInput<KeyCode>>, mut script: ResMut<ScriptedKeys>) {
    script.frame += 1;
    let frame = script.frame;
    for &(at, key) in &script.presses {
        if at == frame {
            keys.press(key);
        } else if at + 1 == frame {
            keys.release(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_parse() {
        assert_eq!(
            parse("esc@60, down@80,enter@100"),
            Ok(vec![
                (60, KeyCode::Escape),
                (80, KeyCode::ArrowDown),
                (100, KeyCode::Enter),
            ])
        );
        assert!(parse("esc").is_err());
        assert!(parse("hyper@3").is_err());
        assert!(parse("esc@soon").is_err());
    }
}
