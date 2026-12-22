/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Rebinding keys: click a binding, press a key. Esc cancels; keys the
//! game keeps for itself (Esc, the debug and time keys) are not taken. A
//! key bound to another action swaps with it, so no two share a key.

use bevy::prelude::*;

use super::PendingSettings;
use crate::{core::KeySettings, input::KeyBindings};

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
}

impl BindAction {
    pub const ALL: [Self; 9] = [
        Self::Forward,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Sprint,
        Self::Jump,
        Self::Crouch,
        Self::Prone,
        Self::Walk,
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
        }
    }
}

/// The action waiting for a key, if any.
#[derive(Resource, Default, Debug)]
pub struct Rebinding(pub Option<BindAction>);

/// Binds `key` to `action`; an action that had `key` takes the old key.
pub fn bind(keys: &mut KeySettings, action: BindAction, key: KeyCode) {
    let old = action.key(keys);
    if let Some(other) = BindAction::ALL
        .into_iter()
        .find(|&other| other != action && other.key(keys) == key)
    {
        *other.key_mut(keys) = old;
    }
    *action.key_mut(keys) = key;
}

/// Takes the next key press for the waiting action. Runs before the pause
/// menu's Esc handling and swallows the Esc that cancels.
pub(super) fn capture_key(
    mut rebinding: ResMut<Rebinding>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    fixed: Res<KeyBindings>,
    pending: Option<ResMut<PendingSettings>>,
) {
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
    let Some(&key) = keys.get_just_pressed().find(|&&key| !fixed.is_fixed(key)) else {
        return;
    };
    bind(&mut pending.0.controls.keys, action, key);
    rebinding.0 = None;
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
        bind(&mut keys, BindAction::Forward, KeyCode::KeyS);
        assert_eq!(keys.forward, KeyCode::KeyS);
        assert_eq!(keys.back, KeyCode::KeyW);
        bind(&mut keys, BindAction::Jump, KeyCode::KeyF);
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
    }
}
