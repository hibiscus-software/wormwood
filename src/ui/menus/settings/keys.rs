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
//!
//! Some actions take a mouse button as well as a key (handoff W3a: aim;
//! W4's fire will): for those a mouse button pressed while the binding
//! waits is taken, once every button has been up since it was chosen,
//! and the click that bound it does not choose a binding again.

use bevy::prelude::*;

use super::{PendingSettings, SettingsNotice};
use crate::{
    core::{Bind, ControlSettings},
    input::KeyBindings,
    ui::widgets::focus::MenuKeysHeld,
};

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
    FoldStock,
    StockLength,
    Charge,
    Reload,
    FastReload,
    CheckMagazine,
    CheckChamber,
    /// A key or a mouse button.
    Aim,
    Fire,
}

impl BindAction {
    pub const ALL: [Self; 42] = [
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
        Self::FoldStock,
        Self::StockLength,
        Self::Charge,
        Self::Reload,
        Self::FastReload,
        Self::CheckMagazine,
        Self::CheckChamber,
        Self::Aim,
        Self::Fire,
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

    /// It may be bound to a mouse button as well as to a key.
    pub fn takes_mouse(self) -> bool {
        matches!(self, Self::Aim | Self::Fire)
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
            Self::FoldStock => "Fold stock",
            Self::StockLength => "Stock length",
            Self::Charge => "Charging handle",
            Self::Reload => "Reload",
            Self::FastReload => "Fast reload",
            Self::CheckMagazine => "Check magazine",
            Self::CheckChamber => "Check chamber",
            Self::Aim => "Aim",
            Self::Fire => "Fire",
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
            Self::FoldStock => "Folds the stock to the side, or swings it out.",
            Self::StockLength => "Draws the stock out a position; from the longest, back in.",
            Self::Aim => {
                "Brings the weapon in the hands to the eye. A key or a mouse button; Esc cancels."
            }
            Self::Fire => "The trigger. A key or a mouse button; Esc cancels.",
            Self::Charge => "Pulls the charging handle back and lets it go.",
            Self::Reload => {
                "Changes the magazine for the fullest one carried and keeps the old one."
            }
            Self::FastReload => "Changes the magazine faster: the old one is let fall.",
            Self::CheckMagazine => "Takes the magazine out far enough to see how full it is.",
            Self::CheckChamber => "Draws the bolt back far enough to see into the chamber.",
            _ => "Choose, then press the new key. Esc cancels.",
        }
    }

    /// What it is bound to.
    pub fn bound(self, controls: &ControlSettings) -> Bind {
        match self {
            Self::Aim => controls.weapon_keys.aim,
            Self::Fire => controls.weapon_keys.fire,
            _ => Bind::Key(self.key(controls)),
        }
    }

    /// The key of an action that takes keys only.
    fn key(self, controls: &ControlSettings) -> KeyCode {
        let (keys, vehicle) = (&controls.keys, &controls.vehicle_keys);
        let weapon = &controls.weapon_keys;
        match self {
            Self::Aim | Self::Fire => unreachable!("answered by `bound`"),
            Self::Charge => weapon.charge,
            Self::Reload => weapon.reload,
            Self::FastReload => weapon.fast_reload,
            Self::CheckMagazine => weapon.check_magazine,
            Self::CheckChamber => weapon.check_chamber,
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
            Self::FoldStock => weapon.fold_stock,
            Self::StockLength => weapon.stock_length,
        }
    }

    /// Whether it can be bound to this.
    fn takes(self, to: Bind) -> bool {
        matches!(to, Bind::Key(_)) || self.takes_mouse()
    }

    /// Binds it, if it takes that.
    fn set(self, controls: &mut ControlSettings, to: Bind) {
        match (self, to) {
            (Self::Aim, to) => controls.weapon_keys.aim = to,
            (Self::Fire, to) => controls.weapon_keys.fire = to,
            (_, Bind::Key(key)) => *self.key_mut(controls) = key,
            (_, Bind::Mouse(_)) => {}
        }
    }

    fn key_mut(self, controls: &mut ControlSettings) -> &mut KeyCode {
        let weapon = &mut controls.weapon_keys;
        let (keys, vehicle) = (&mut controls.keys, &mut controls.vehicle_keys);
        match self {
            Self::Aim | Self::Fire => unreachable!("set by `set`"),
            Self::Charge => &mut weapon.charge,
            Self::Reload => &mut weapon.reload,
            Self::FastReload => &mut weapon.fast_reload,
            Self::CheckMagazine => &mut weapon.check_magazine,
            Self::CheckChamber => &mut weapon.check_chamber,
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
            Self::FoldStock => &mut weapon.fold_stock,
            Self::StockLength => &mut weapon.stock_length,
        }
    }
}

/// The action waiting for a key, if any.
#[derive(Resource, Default, Debug)]
pub struct Rebinding(pub Option<BindAction>);

/// The mouse button that has just bound an action: until it is let go,
/// its click does not choose a binding.
#[derive(Resource, Default, Debug)]
pub struct MouseBound(pub Option<MouseButton>);

/// Binds `action` to a key or a mouse button; an action that had it and
/// could be asked for by the same press takes the old one and is
/// returned. Walking and driving keep their own keys: W is forward and
/// the throttle. Refused, with the action that has it, where that
/// action cannot take the old one (a key-only action offered a mouse
/// button), or where `action` itself does not take a mouse button.
pub fn bind(
    keys: &mut ControlSettings,
    action: BindAction,
    to: impl Into<Bind>,
) -> Result<Option<BindAction>, BindAction> {
    let to = to.into();
    if !action.takes(to) {
        return Err(action);
    }
    let old = action.bound(keys);
    let other = BindAction::ALL
        .into_iter()
        .find(|&other| other != action && other.meets(action) && other.bound(keys) == to);
    if let Some(other) = other {
        if !other.takes(old) {
            return Err(other);
        }
        other.set(keys, old);
    }
    action.set(keys, to);
    Ok(other)
}

/// True if `action` may be bound to `key`: not one the game keeps, except
/// that the HUD check may have the key it shares with the free-fly chord,
/// and the two weapon slots the Quick Use keys kept for them (`2` and
/// `3`), which then are not Quick Use; and the reload may have the key
/// that turns a dragged item, which acts only in the Gear screen, where
/// no weapon is worked.
fn free_for(fixed: &KeyBindings, action: BindAction, key: KeyCode) -> bool {
    let slot = matches!(action, BindAction::WeaponSling | BindAction::WeaponBack)
        && fixed.quick_use[1..3].contains(&key);
    let reload = action == BindAction::Reload && key == fixed.rotate_item;
    !fixed.is_fixed(key)
        || slot
        || reload
        || (action == BindAction::CheckHud && key == fixed.toggle_free_fly)
}

/// Takes the next key press for the waiting action. Runs before the pause
/// menu's Esc handling and swallows the Esc that cancels.
pub(super) fn capture_key(
    mut rebinding: ResMut<Rebinding>,
    (mut keys, buttons): (ResMut<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>),
    fixed: Res<KeyBindings>,
    pending: Option<ResMut<PendingSettings>>,
    mut held: ResMut<MenuKeysHeld>,
    mut notice: ResMut<SettingsNotice>,
    (mut mouse_bound, mut buttons_were_up): (ResMut<MouseBound>, Local<bool>),
) {
    held.set_if_neq(MenuKeysHeld(rebinding.0.is_some()));
    // The click that bound a button is over the frame after the button
    // is let go.
    if mouse_bound
        .0
        .is_some_and(|button| !buttons.pressed(button) && !buttons.just_released(button))
    {
        mouse_bound.0 = None;
    }
    let Some(action) = rebinding.0 else {
        *buttons_were_up = false;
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
    // A mouse button counts once every button has been up since the
    // binding was chosen: the click that chose it is not the answer.
    let button = buttons
        .get_just_pressed()
        .next()
        .copied()
        .filter(|_| action.takes_mouse() && *buttons_were_up);
    if buttons.get_pressed().next().is_none() {
        *buttons_were_up = true;
    }
    let to = match (keys.get_just_pressed().next().copied(), button) {
        (Some(key), _) => Bind::Key(key),
        (None, Some(button)) => Bind::Mouse(button),
        (None, None) => return,
    };
    if let Bind::Key(key) = to
        && !free_for(&fixed, action, key)
    {
        notice.say(format!(
            "{} is reserved by the game. Press another key, or Esc to cancel.",
            key_name(key)
        ));
        return;
    }
    let old = action.bound(&pending.0.controls);
    match bind(&mut pending.0.controls, action, to) {
        Ok(Some(other)) => notice.say(format!(
            "{} was on {}: {} now has {}.",
            bind_name(to),
            other.label(),
            other.label(),
            bind_name(old)
        )),
        Ok(None) => notice.clear(),
        Err(other) => {
            notice.say(format!(
                "{} is on {}, which cannot take {}. Rebind {} first, or press another key.",
                bind_name(to),
                other.label(),
                bind_name(old),
                other.label()
            ));
            return;
        }
    }
    rebinding.0 = None;
    *buttons_were_up = false;
    match to {
        // The key that was just bound is still down: it is not a menu key.
        Bind::Key(key) => {
            keys.clear_just_pressed(key);
        }
        Bind::Mouse(button) => mouse_bound.0 = Some(button),
    }
}

/// A short upper-case name for what an action is bound to.
pub fn bind_name(bound: Bind) -> String {
    match bound {
        Bind::Key(key) => key_name(key),
        Bind::Mouse(MouseButton::Left) => "LEFT MOUSE".to_owned(),
        Bind::Mouse(MouseButton::Right) => "RIGHT MOUSE".to_owned(),
        Bind::Mouse(MouseButton::Middle) => "MIDDLE MOUSE".to_owned(),
        Bind::Mouse(MouseButton::Back) => "MOUSE 4".to_owned(),
        Bind::Mouse(MouseButton::Forward) => "MOUSE 5".to_owned(),
        Bind::Mouse(MouseButton::Other(n)) => format!("MOUSE {n}"),
    }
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
        let swapped = bind(&mut controls, BindAction::Forward, KeyCode::KeyS).unwrap();
        assert_eq!(swapped, Some(BindAction::Back));
        assert_eq!(controls.keys.forward, KeyCode::KeyS);
        assert_eq!(controls.keys.back, KeyCode::KeyW);
        // G is the front axle's at the wheel: on foot it is free.
        assert_eq!(
            bind(&mut controls, BindAction::Jump, KeyCode::KeyG).unwrap(),
            None
        );
        assert_eq!(controls.keys.jump, KeyCode::KeyG);
        assert_eq!(controls.vehicle_keys.front_axle, KeyCode::KeyG);
    }

    /// The driving keys swap among themselves, share keys with walking,
    /// and give way to the keys that work in a seat as well.
    #[test]
    fn driving_keys_are_a_set_of_their_own() {
        let mut controls = ControlSettings::default();
        assert_eq!(controls.vehicle_keys.throttle, controls.keys.forward);
        let swapped = bind(&mut controls, BindAction::Horn, KeyCode::KeyL).unwrap();
        assert_eq!(swapped, Some(BindAction::Lights));
        assert_eq!(controls.vehicle_keys.horn, KeyCode::KeyL);
        assert_eq!(controls.vehicle_keys.lights, KeyCode::KeyH);
        // Sprint keeps Left Shift when the clutch moves off it.
        assert_eq!(
            bind(&mut controls, BindAction::Clutch, KeyCode::KeyC).unwrap(),
            None
        );
        assert_eq!(controls.keys.sprint, KeyCode::ShiftLeft);
        assert_eq!(controls.keys.crouch, KeyCode::KeyC);
        // Interact works at the wheel: a driving key that takes F hands
        // it the key it had.
        let swapped = bind(&mut controls, BindAction::Wipers, KeyCode::KeyF).unwrap();
        assert_eq!(swapped, Some(BindAction::Interact));
        assert_eq!(controls.keys.interact, KeyCode::KeyO);
        assert_eq!(BindAction::ALL.iter().filter(|a| a.driving()).count(), 15);
        // The lean keys are keys on foot: the smooth lean and the
        // shifter share Left Alt, and a lean key that takes a key on
        // foot swaps with it.
        assert!(!BindAction::LeanSmooth.driving());
        assert_eq!(controls.keys.lean_smooth, controls.vehicle_keys.shifter);
        let swapped = bind(&mut controls, BindAction::LeanLeft, KeyCode::KeyC).unwrap();
        assert_eq!(swapped, Some(BindAction::Crouch));
        assert_eq!(controls.keys.lean_left, KeyCode::KeyC);
        assert_eq!(controls.keys.crouch, KeyCode::KeyQ);
    }

    /// Aim takes a mouse button or a key, swaps with the keys on foot,
    /// and no key-only action is left holding a mouse button.
    #[test]
    fn aim_takes_a_mouse_button() {
        let mut controls = ControlSettings::default();
        assert_eq!(
            BindAction::Aim.bound(&controls),
            Bind::Mouse(MouseButton::Right)
        );
        assert!(BindAction::Aim.takes_mouse() && !BindAction::Aim.driving());
        assert_eq!(
            bind(&mut controls, BindAction::Aim, MouseButton::Middle),
            Ok(None)
        );
        assert_eq!(controls.weapon_keys.aim, Bind::Mouse(MouseButton::Middle));
        // Crouch cannot take the mouse button aim would hand it.
        assert_eq!(
            bind(&mut controls, BindAction::Aim, KeyCode::KeyC),
            Err(BindAction::Crouch)
        );
        assert_eq!(controls.keys.crouch, KeyCode::KeyC);
        // A free key is taken, and then it swaps like any key on foot.
        assert_eq!(
            bind(&mut controls, BindAction::Aim, KeyCode::KeyZ),
            Ok(None)
        );
        assert_eq!(
            bind(&mut controls, BindAction::Crouch, KeyCode::KeyZ),
            Ok(Some(BindAction::Aim))
        );
        assert_eq!(controls.weapon_keys.aim, Bind::Key(KeyCode::KeyC));
        // A key-only action is not bound to a mouse button.
        assert_eq!(
            bind(&mut controls, BindAction::Jump, MouseButton::Left),
            Err(BindAction::Jump)
        );
        assert_eq!(controls.keys.jump, KeyCode::Space);
        assert_eq!(bind_name(Bind::Mouse(MouseButton::Right)), "RIGHT MOUSE");
        assert_eq!(bind_name(Bind::Key(KeyCode::KeyW)), "W");
        // It is written to the settings file and read back.
        let text = ron::to_string(&controls.weapon_keys).unwrap();
        assert!(text.contains("aim:Key(KeyC)"), "{text}");
        let read: crate::core::WeaponKeys = ron::from_str("(aim: Mouse(Left))").unwrap();
        assert_eq!(read.aim, Bind::Mouse(MouseButton::Left));
        assert_eq!(read.sling, KeyCode::Digit2);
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
        // R turns a dragged item in the Gear screen and reloads out of
        // it; nothing else may have it.
        assert!(free_for(&fixed, BindAction::Reload, KeyCode::KeyR));
        assert!(!free_for(&fixed, BindAction::FastReload, KeyCode::KeyR));
    }

    /// The weapon keys are keys on foot: they swap with the walking keys
    /// and share keys with the driving seat.
    #[test]
    fn weapon_keys_are_keys_on_foot() {
        let mut controls = ControlSettings::default();
        assert!(!BindAction::FireMode.driving());
        let swapped = bind(&mut controls, BindAction::FireMode, KeyCode::KeyC).unwrap();
        assert_eq!(swapped, Some(BindAction::Crouch));
        assert_eq!(controls.keys.crouch, KeyCode::KeyB);
        // H is the horn's at the wheel.
        assert_eq!(
            bind(&mut controls, BindAction::FoldStock, KeyCode::KeyH).unwrap(),
            None
        );
        assert_eq!(controls.vehicle_keys.horn, KeyCode::KeyH);
        let swapped = bind(&mut controls, BindAction::WeaponSling, KeyCode::Digit3).unwrap();
        assert_eq!(swapped, Some(BindAction::WeaponBack));
        assert_eq!(controls.weapon_keys.back, KeyCode::Digit2);
    }
}
