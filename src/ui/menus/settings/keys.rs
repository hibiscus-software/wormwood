/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Rebinding keys: choose a binding, press a key. Esc cancels (and is not
//! seen by the screen behind); keys the game keeps for itself (Esc, the
//! debug and time keys) are not taken, and the screen says so. A key bound
//! to another action swaps with it, so no two share a key, and the screen
//! says which.

use bevy::prelude::*;

use super::{PendingSettings, SettingsNotice};
use crate::{core::KeySettings, input::KeyBindings, ui::widgets::focus::MenuKeysHeld};

/// A rebindable action.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindAction {
    Forward,
    Back,
    Left,
    Right,
    Sprint,
    Jump,
    Crouch,
    Prone,
    Walk,
    CheckHud,
    Interact,
    Inventory,
    RotateItem,
}

impl BindAction {
    pub const ALL: [Self; 13] = [
        Self::Forward,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Sprint,
        Self::Jump,
        Self::Crouch,
        Self::Prone,
        Self::Walk,
        Self::CheckHud,
        Self::Interact,
        Self::Inventory,
        Self::RotateItem,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Forward => "Forward",
            Self::Back => "Back",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Sprint => "Sprint",
            Self::Jump => "Jump",
            Self::Crouch => "Crouch",
            Self::Prone => "Prone",
            Self::Walk => "Walk",
            Self::CheckHud => "Check HUD",
            Self::Interact => "Interact",
            Self::Inventory => "Inventory",
            Self::RotateItem => "Rotate item",
        }
    }

    /// One short line about the action, shown while it has the focus.
    pub fn help(self) -> &'static str {
        match self {
            Self::Crouch => "Tap to crouch or stand. Hold and scroll to set the height.",
            Self::Prone => "Lie down, or get up again.",
            Self::Walk => "Switches the slow walk on and off.",
            Self::Sprint => "Hold to sprint. Forward only, and it stands you up.",
            Self::CheckHud => "Hold or tap to show the hidden parts of the HUD and the bearing.",
            Self::Interact => "Picks up what is under the crosshair.",
            Self::Inventory => "Opens and closes the inventory.",
            Self::RotateItem => "Turns what you are dragging in the inventory.",
            _ => "Choose, then press the new key. Esc cancels.",
        }
    }

    pub fn key(self, keys: &KeySettings) -> KeyCode {
        match self {
            Self::Forward => keys.forward,
            Self::Back => keys.back,
            Self::Left => keys.left,
            Self::Right => keys.right,
            Self::Sprint => keys.sprint,
            Self::Jump => keys.jump,
            Self::Crouch => keys.crouch,
            Self::Prone => keys.prone,
            Self::Walk => keys.walk,
            Self::CheckHud => keys.check_hud,
            Self::Interact => keys.interact,
            Self::Inventory => keys.inventory,
            Self::RotateItem => keys.rotate_item,
        }
    }

    fn key_mut(self, keys: &mut KeySettings) -> &mut KeyCode {
        match self {
            Self::Forward => &mut keys.forward,
            Self::Back => &mut keys.back,
            Self::Left => &mut keys.left,
            Self::Right => &mut keys.right,
            Self::Sprint => &mut keys.sprint,
            Self::Jump => &mut keys.jump,
            Self::Crouch => &mut keys.crouch,
            Self::Prone => &mut keys.prone,
            Self::Walk => &mut keys.walk,
            Self::CheckHud => &mut keys.check_hud,
            Self::Interact => &mut keys.interact,
            Self::Inventory => &mut keys.inventory,
            Self::RotateItem => &mut keys.rotate_item,
        }
    }
}

/// The action waiting for a key, if any.
#[derive(Resource, Default, Debug)]
pub struct Rebinding(pub Option<BindAction>);

/// Binds `key` to `action`; an action that had `key` takes the old key
/// and is returned.
pub fn bind(keys: &mut KeySettings, action: BindAction, key: KeyCode) -> Option<BindAction> {
    let old = action.key(keys);
    let other = BindAction::ALL
        .into_iter()
        .find(|&other| other != action && other.key(keys) == key);
    if let Some(other) = other {
        *other.key_mut(keys) = old;
    }
    *action.key_mut(keys) = key;
    other
}

/// True if `action` may be bound to `key`: not one the game keeps, except
/// that the HUD check may have the key it shares with the free-fly chord.
fn free_for(fixed: &KeyBindings, action: BindAction, key: KeyCode) -> bool {
    !fixed.is_fixed(key) || (action == BindAction::CheckHud && key == fixed.toggle_free_fly)
}

/// Takes the next key press for the waiting action. Runs before the pause
/// menu's Esc handling and swallows the Esc that cancels.
pub(super) fn capture_key(
    mut rebinding: ResMut<Rebinding>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    fixed: Res<KeyBindings>,
    pending: Option<ResMut<PendingSettings>>,
    mut held: ResMut<MenuKeysHeld>,
    mut notice: ResMut<SettingsNotice>,
) {
    held.set_if_neq(MenuKeysHeld(rebinding.0.is_some()));
    let Some(action) = rebinding.0 else {
        return;
    };
    let Some(mut pending) = pending else {
        rebinding.0 = None;
        return;
    };
    if keys.just_pressed(KeyCode::Escape) {
        keys.clear_just_pressed(KeyCode::Escape);
        rebinding.0 = None;
        return;
    }
    let Some(&key) = keys.get_just_pressed().next() else {
        return;
    };
    if !free_for(&fixed, action, key) {
        notice.say(format!(
            "{} is reserved by the game. Press another key, or Esc to cancel.",
            key_name(key)
        ));
        return;
    }
    let old = action.key(&pending.0.controls.keys);
    match bind(&mut pending.0.controls.keys, action, key) {
        Some(other) => notice.say(format!(
            "{} was on {}: {} now has {}.",
            key_name(key),
            other.label(),
            other.label(),
            key_name(old)
        )),
        None => notice.clear(),
    }
    rebinding.0 = None;
    // The key that was just bound is still down: it is not a menu key.
    keys.clear_just_pressed(key);
}

/// A short upper-case name for a key.
pub fn key_name(key: KeyCode) -> String {
    let debug = format!("{key:?}");
    let named = match key {
        KeyCode::Space => "Space",
        KeyCode::ShiftLeft => "L Shift",
        KeyCode::ShiftRight => "R Shift",
        KeyCode::ControlLeft => "L Ctrl",
        KeyCode::ControlRight => "R Ctrl",
        KeyCode::AltLeft => "L Alt",
        KeyCode::AltRight => "R Alt",
        KeyCode::CapsLock => "Caps Lock",
        KeyCode::ArrowUp => "Up",
        KeyCode::ArrowDown => "Down",
        KeyCode::ArrowLeft => "Left",
        KeyCode::ArrowRight => "Right",
        KeyCode::Backquote => "`",
        KeyCode::Comma => ",",
        KeyCode::Period => ".",
        KeyCode::Slash => "/",
        KeyCode::Semicolon => ";",
        KeyCode::Quote => "'",
        KeyCode::Backslash => "\\",
        _ => {
            let short = debug
                .strip_prefix("Key")
                .or_else(|| debug.strip_prefix("Digit"))
                .map(str::to_string)
                .or_else(|| {
                    debug
                        .strip_prefix("Numpad")
                        .map(|rest| format!("Num {rest}"))
                });
            return short.unwrap_or(debug).to_uppercase();
        }
    };
    named.to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taking_a_used_key_swaps() {
        let mut keys = KeySettings::default();
        let swapped = bind(&mut keys, BindAction::Forward, KeyCode::KeyS);
        assert_eq!(swapped, Some(BindAction::Back));
        assert_eq!(keys.forward, KeyCode::KeyS);
        assert_eq!(keys.back, KeyCode::KeyW);
        assert_eq!(bind(&mut keys, BindAction::Jump, KeyCode::KeyF), None);
        assert_eq!(keys.jump, KeyCode::KeyF);
    }

    #[test]
    fn names() {
        assert_eq!(key_name(KeyCode::KeyW), "W");
        assert_eq!(key_name(KeyCode::Digit3), "3");
        assert_eq!(key_name(KeyCode::ShiftLeft), "L SHIFT");
        assert_eq!(key_name(KeyCode::Numpad8), "NUM 8");
        assert_eq!(key_name(KeyCode::Tab), "TAB");
    }

    #[test]
    fn fixed_keys_are_not_rebindable() {
        let fixed = KeyBindings::default();
        assert!(fixed.is_fixed(KeyCode::F1));
        assert!(!fixed.is_fixed(KeyCode::KeyW));
        // F1 is the HUD check's by default and only the HUD check's.
        assert!(free_for(&fixed, BindAction::CheckHud, KeyCode::F1));
        assert!(!free_for(&fixed, BindAction::Jump, KeyCode::F1));
        assert!(!free_for(&fixed, BindAction::CheckHud, KeyCode::F3));
    }
}
