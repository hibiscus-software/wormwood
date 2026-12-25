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
use crate::{core::ControlSettings, input::KeyBindings, ui::widgets::focus::MenuKeysHeld};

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
    LeanLeft,
    LeanRight,
    LeanSmooth,
    // At the wheel (the Driving page).
    Throttle,
    Brake,
    SteerLeft,
    SteerRight,
    Clutch,
    Handbrake,
    Shifter,
    Ignition,
    Horn,
    Lights,
    Wipers,
    IndicatorLeft,
    IndicatorRight,
    FrontAxle,
    Range,
    // A weapon's (the Weapons page): on foot.
    WeaponSling,
    WeaponBack,
    FireMode,
    RearSight,
    FrontSight,
    FoldStock,
    StockLength,
}

impl BindAction {
    pub const ALL: [Self; 37] = [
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
        Self::LeanLeft,
        Self::LeanRight,
        Self::LeanSmooth,
        Self::Throttle,
        Self::Brake,
        Self::SteerLeft,
        Self::SteerRight,
        Self::Clutch,
        Self::Handbrake,
        Self::Shifter,
        Self::Ignition,
        Self::Horn,
        Self::Lights,
        Self::Wipers,
        Self::IndicatorLeft,
        Self::IndicatorRight,
        Self::FrontAxle,
        Self::Range,
        Self::WeaponSling,
        Self::WeaponBack,
        Self::FireMode,
        Self::RearSight,
        Self::FrontSight,
        Self::FoldStock,
        Self::StockLength,
    ];

    /// A key of the driving seat: it is live only there, where the keys
    /// of walking are not, so the two sets may share keys.
    pub fn driving(self) -> bool {
        Self::ALL
            .iter()
            .position(|&action| action == self)
            .is_some_and(|at| (15..30).contains(&at))
    }

    /// On foot, but live in a seat as well: no driving key may share its
    /// key.
    fn everywhere(self) -> bool {
        matches!(self, Self::CheckHud | Self::Interact | Self::Inventory)
    }

    /// Whether the two could be asked for by one press.
    fn meets(self, other: Self) -> bool {
        self.driving() == other.driving()
            || (self.everywhere() && other.driving())
            || (self.driving() && other.everywhere())
    }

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
            Self::LeanLeft => "Lean left",
            Self::LeanRight => "Lean right",
            Self::LeanSmooth => "Smooth lean",
            Self::Throttle => "Throttle",
            Self::Brake => "Brake",
            Self::SteerLeft => "Steer left",
            Self::SteerRight => "Steer right",
            Self::Clutch => "Clutch",
            Self::Handbrake => "Handbrake",
            Self::Shifter => "Shifter",
            Self::Ignition => "Ignition",
            Self::Horn => "Horn",
            Self::Lights => "Lights",
            Self::Wipers => "Wipers",
            Self::IndicatorLeft => "Indicator left",
            Self::IndicatorRight => "Indicator right",
            Self::FrontAxle => "Front axle",
            Self::Range => "Low range",
            Self::WeaponSling => "Weapon on sling",
            Self::WeaponBack => "Weapon on back",
            Self::FireMode => "Fire selector",
            Self::RearSight => "Rear sight",
            Self::FrontSight => "Front sight",
            Self::FoldStock => "Fold stock",
            Self::StockLength => "Stock length",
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
            Self::LeanLeft | Self::LeanRight => {
                "Leans while held, or until pressed again with Lean toggle. A sprint ends it."
            }
            Self::LeanSmooth => {
                "Held, Left and Right lean by degrees and do not strafe. The lean stays."
            }
            Self::Brake => "The foot brake. It never selects reverse.",
            Self::Clutch => "The clutch pedal. A foot on it takes the clutch from the helper.",
            Self::Handbrake => "Sets the handbrake, or lets it off.",
            Self::Shifter => {
                "Hold and move the mouse to move the gear lever. The clutch works itself."
            }
            Self::Ignition => "Tap to turn the ignition on or off. Hold with it on to start.",
            Self::Lights => "Off, dim, bright.",
            Self::IndicatorLeft | Self::IndicatorRight => {
                "On or off. It cancels as the wheel comes back from the turn."
            }
            Self::FrontAxle => "Engages the front axle, or frees it.",
            Self::Range => "Low or high range. Low needs the front axle and under 5 km/h.",
            Self::WeaponSling | Self::WeaponBack => {
                "Brings the weapon carried there up into the hands, or puts it away again."
            }
            Self::FireMode => "Steps the selector of the weapon in the hands: safe, semi, auto.",
            Self::RearSight | Self::FrontSight => "Raises the folding sight, or folds it down.",
            Self::FoldStock => "Folds the stock to the side, or swings it out.",
            Self::StockLength => "Draws the stock out a position; from the longest, back in.",
            _ => "Choose, then press the new key. Esc cancels.",
        }
    }

    pub fn key(self, controls: &ControlSettings) -> KeyCode {
        let (keys, vehicle) = (&controls.keys, &controls.vehicle_keys);
        let weapon = &controls.weapon_keys;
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
            Self::LeanLeft => keys.lean_left,
            Self::LeanRight => keys.lean_right,
            Self::LeanSmooth => keys.lean_smooth,
            Self::Throttle => vehicle.throttle,
            Self::Brake => vehicle.brake,
            Self::SteerLeft => vehicle.steer_left,
            Self::SteerRight => vehicle.steer_right,
            Self::Clutch => vehicle.clutch,
            Self::Handbrake => vehicle.handbrake,
            Self::Shifter => vehicle.shifter,
            Self::Ignition => vehicle.ignition,
            Self::Horn => vehicle.horn,
            Self::Lights => vehicle.lights,
            Self::Wipers => vehicle.wipers,
            Self::IndicatorLeft => vehicle.indicator_left,
            Self::IndicatorRight => vehicle.indicator_right,
            Self::FrontAxle => vehicle.front_axle,
            Self::Range => vehicle.range,
            Self::WeaponSling => weapon.sling,
            Self::WeaponBack => weapon.back,
            Self::FireMode => weapon.fire_mode,
            Self::RearSight => weapon.rear_sight,
            Self::FrontSight => weapon.front_sight,
            Self::FoldStock => weapon.fold_stock,
            Self::StockLength => weapon.stock_length,
        }
    }

    fn key_mut(self, controls: &mut ControlSettings) -> &mut KeyCode {
        let weapon = &mut controls.weapon_keys;
        let (keys, vehicle) = (&mut controls.keys, &mut controls.vehicle_keys);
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
            Self::LeanLeft => &mut keys.lean_left,
            Self::LeanRight => &mut keys.lean_right,
            Self::LeanSmooth => &mut keys.lean_smooth,
            Self::Throttle => &mut vehicle.throttle,
            Self::Brake => &mut vehicle.brake,
            Self::SteerLeft => &mut vehicle.steer_left,
            Self::SteerRight => &mut vehicle.steer_right,
            Self::Clutch => &mut vehicle.clutch,
            Self::Handbrake => &mut vehicle.handbrake,
            Self::Shifter => &mut vehicle.shifter,
            Self::Ignition => &mut vehicle.ignition,
            Self::Horn => &mut vehicle.horn,
            Self::Lights => &mut vehicle.lights,
            Self::Wipers => &mut vehicle.wipers,
            Self::IndicatorLeft => &mut vehicle.indicator_left,
            Self::IndicatorRight => &mut vehicle.indicator_right,
            Self::FrontAxle => &mut vehicle.front_axle,
            Self::Range => &mut vehicle.range,
            Self::WeaponSling => &mut weapon.sling,
            Self::WeaponBack => &mut weapon.back,
            Self::FireMode => &mut weapon.fire_mode,
            Self::RearSight => &mut weapon.rear_sight,
            Self::FrontSight => &mut weapon.front_sight,
            Self::FoldStock => &mut weapon.fold_stock,
            Self::StockLength => &mut weapon.stock_length,
        }
    }
}

/// The action waiting for a key, if any.
#[derive(Resource, Default, Debug)]
pub struct Rebinding(pub Option<BindAction>);

/// Binds `key` to `action`; an action that had `key` and could be asked
/// for by the same press takes the old key and is returned. Walking and
/// driving keep their own keys: W is forward and the throttle.
pub fn bind(keys: &mut ControlSettings, action: BindAction, key: KeyCode) -> Option<BindAction> {
    let old = action.key(keys);
    let other = BindAction::ALL
        .into_iter()
        .find(|&other| other != action && other.meets(action) && other.key(keys) == key);
    if let Some(other) = other {
        *other.key_mut(keys) = old;
    }
    *action.key_mut(keys) = key;
    other
}

/// True if `action` may be bound to `key`: not one the game keeps, except
/// that the HUD check may have the key it shares with the free-fly chord,
/// and the two weapon slots the Quick Use keys kept for them (`2` and
/// `3`), which then are not Quick Use.
fn free_for(fixed: &KeyBindings, action: BindAction, key: KeyCode) -> bool {
    let slot = matches!(action, BindAction::WeaponSling | BindAction::WeaponBack)
        && fixed.quick_use[1..3].contains(&key);
    !fixed.is_fixed(key) || slot || (action == BindAction::CheckHud && key == fixed.toggle_free_fly)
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
    let old = action.key(&pending.0.controls);
    match bind(&mut pending.0.controls, action, key) {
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
        let mut controls = ControlSettings::default();
        let swapped = bind(&mut controls, BindAction::Forward, KeyCode::KeyS);
        assert_eq!(swapped, Some(BindAction::Back));
        assert_eq!(controls.keys.forward, KeyCode::KeyS);
        assert_eq!(controls.keys.back, KeyCode::KeyW);
        // G is the front axle's at the wheel: on foot it is free.
        assert_eq!(bind(&mut controls, BindAction::Jump, KeyCode::KeyG), None);
        assert_eq!(controls.keys.jump, KeyCode::KeyG);
        assert_eq!(controls.vehicle_keys.front_axle, KeyCode::KeyG);
    }

    /// The driving keys swap among themselves, share keys with walking,
    /// and give way to the keys that work in a seat as well.
    #[test]
    fn driving_keys_are_a_set_of_their_own() {
        let mut controls = ControlSettings::default();
        assert_eq!(controls.vehicle_keys.throttle, controls.keys.forward);
        let swapped = bind(&mut controls, BindAction::Horn, KeyCode::KeyL);
        assert_eq!(swapped, Some(BindAction::Lights));
        assert_eq!(controls.vehicle_keys.horn, KeyCode::KeyL);
        assert_eq!(controls.vehicle_keys.lights, KeyCode::KeyH);
        // Sprint keeps Left Shift when the clutch moves off it.
        assert_eq!(bind(&mut controls, BindAction::Clutch, KeyCode::KeyC), None);
        assert_eq!(controls.keys.sprint, KeyCode::ShiftLeft);
        assert_eq!(controls.keys.crouch, KeyCode::KeyC);
        // Interact works at the wheel: a driving key that takes F hands
        // it the key it had.
        let swapped = bind(&mut controls, BindAction::Wipers, KeyCode::KeyF);
        assert_eq!(swapped, Some(BindAction::Interact));
        assert_eq!(controls.keys.interact, KeyCode::KeyO);
        assert_eq!(BindAction::ALL.iter().filter(|a| a.driving()).count(), 15);
        // The lean keys are keys on foot: the smooth lean and the
        // shifter share Left Alt, and a lean key that takes a key on
        // foot swaps with it.
        assert!(!BindAction::LeanSmooth.driving());
        assert_eq!(controls.keys.lean_smooth, controls.vehicle_keys.shifter);
        let swapped = bind(&mut controls, BindAction::LeanLeft, KeyCode::KeyC);
        assert_eq!(swapped, Some(BindAction::Crouch));
        assert_eq!(controls.keys.lean_left, KeyCode::KeyC);
        assert_eq!(controls.keys.crouch, KeyCode::KeyQ);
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
        // The Quick Use keys are the game's, but 2 and 3 are kept for
        // the weapon slots.
        assert!(free_for(&fixed, BindAction::WeaponBack, KeyCode::Digit2));
        assert!(!free_for(&fixed, BindAction::WeaponBack, KeyCode::Digit4));
        assert!(!free_for(&fixed, BindAction::FireMode, KeyCode::Digit2));
    }

    /// The weapon keys are keys on foot: they swap with the walking keys
    /// and share keys with the driving seat.
    #[test]
    fn weapon_keys_are_keys_on_foot() {
        let mut controls = ControlSettings::default();
        assert!(!BindAction::FireMode.driving());
        let swapped = bind(&mut controls, BindAction::FireMode, KeyCode::KeyC);
        assert_eq!(swapped, Some(BindAction::Crouch));
        assert_eq!(controls.keys.crouch, KeyCode::KeyB);
        // H is the horn's at the wheel.
        assert_eq!(
            bind(&mut controls, BindAction::RearSight, KeyCode::KeyH),
            None
        );
        assert_eq!(controls.vehicle_keys.horn, KeyCode::KeyH);
        let swapped = bind(&mut controls, BindAction::WeaponSling, KeyCode::Digit3);
        assert_eq!(swapped, Some(BindAction::WeaponBack));
        assert_eq!(controls.weapon_keys.back, KeyCode::Digit2);
    }
}
