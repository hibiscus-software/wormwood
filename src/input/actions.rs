/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Key bindings and the per-frame action state derived from them.

use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
};

use super::cursor::CursorGrab;
use crate::{
    app::Play,
    core::{KeySettings, Settings, VehicleKeys, WeaponKeys},
};

/// The keys that, held, make the free-fly key toggle the free-fly camera.
pub const FREE_FLY_WITH: [KeyCode; 2] = [KeyCode::ShiftLeft, KeyCode::ShiftRight];

/// How many pixels of a pixel-precise scroll (a touchpad) count as one
/// notch of a wheel.
const SCROLL_PIXELS_PER_NOTCH: f32 = 100.0;

/// Which physical keys drive which actions. Movement, sprint, jump, crouch,
/// prone, walk, the HUD check, interact and the inventory come from the
/// settings (rebindable in the menu); the inventory's rotate key and the
/// Quick Use keys from the settings file (the menu's page is full); the
/// rest are fixed.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct KeyBindings {
    pub forward: KeyCode,
    pub back: KeyCode,
    pub left: KeyCode,
    pub right: KeyCode,
    pub sprint: KeyCode,
    pub jump: KeyCode,
    /// Tapped, crouch or stand; held, the scroll wheel sets the crouch's
    /// height.
    pub crouch: KeyCode,
    pub prone: KeyCode,
    /// Switches the slow walk on and off.
    pub walk: KeyCode,
    /// Shows the HUD's contextual parts while held (or for a moment after
    /// a tap).
    pub check_hud: KeyCode,
    /// The key for most things, starting with picking items up.
    pub interact: KeyCode,
    /// Opens and closes the Gear screen.
    pub inventory: KeyCode,
    /// Turns a dragged item a quarter.
    pub rotate_item: KeyCode,
    /// Quick Use: uses the linked item in play, inspects it in the Gear
    /// screen.
    pub quick_use: [KeyCode; 10],
    /// Lean left and right, and the key that makes the strafe keys lean
    /// by degrees (handoff 12). From the settings file.
    pub lean_left: KeyCode,
    pub lean_right: KeyCode,
    pub lean_smooth: KeyCode,
    pub descend: KeyCode,
    /// The free-fly camera, pressed with Shift ([`FREE_FLY_WITH`]): on
    /// its own the key is the HUD check's.
    pub toggle_free_fly: KeyCode,
    pub toggle_physics_debug: KeyCode,
    pub toggle_overlay: KeyCode,
    pub toggle_weather_panel: KeyCode,
    pub toggle_character_panel: KeyCode,
    pub toggle_spawn_panel: KeyCode,
    pub toggle_vitals_panel: KeyCode,
    pub toggle_vehicle_panel: KeyCode,
    pub toggle_weapon_panel: KeyCode,
    /// The keys of whoever drives a vehicle (handoff V5): they act only
    /// while [`Driving`] is set, from the driving seat or by the vehicle
    /// panel's debug drive, and then the keys they share with the player
    /// on foot (movement, sprint, jump) are theirs alone.
    pub vehicle: VehicleKeys,
    /// The keys of a weapon (handoff W3): on foot only. A slot's key
    /// that is also a Quick Use key is the slot's.
    pub weapon: WeaponKeys,
    /// Aims the weapon in the hands. A mouse button, so not rebound by
    /// the menu.
    pub aim: MouseButton,
    /// The map key. Held, the scroll wheel zooms the minimap; on its own
    /// it will open the full map once there is one.
    pub map: KeyCode,
    /// Seated in a vehicle: looks out of the body or at the vehicle from
    /// outside (handoff V4). On foot it does nothing yet.
    pub view: KeyCode,
    /// Saves a picture of the window (`app::screenshot`). Works in the
    /// menus too, so it is read straight from the keyboard, not through
    /// [`Actions`].
    pub screenshot: KeyCode,
    /// Brings a storm cell in from upwind.
    pub summon_storm: KeyCode,
    /// Strikes lightning in front of the camera.
    pub strike_lightning: KeyCode,
    /// The open debug panel: select a row, change it, clear its override,
    /// clear every override, do what the row does.
    pub panel_up: KeyCode,
    pub panel_down: KeyCode,
    pub panel_left: KeyCode,
    pub panel_right: KeyCode,
    pub panel_clear: KeyCode,
    pub panel_clear_all: KeyCode,
    pub panel_accept: KeyCode,
    pub time_back: KeyCode,
    pub time_forward: KeyCode,
    pub time_pause: KeyCode,
    pub time_slower: KeyCode,
    pub time_faster: KeyCode,
    pub day_back: KeyCode,
    pub day_forward: KeyCode,
    /// Weather presets: clear, scattered, broken, overcast, low overcast.
    /// Only while the weather panel is open: in play the number keys are
    /// Quick Use.
    pub weather_presets: [KeyCode; 5],
    /// Hands the weather back to the simulation. Also only with the panel.
    pub weather_release: KeyCode,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            forward: KeyCode::KeyW,
            back: KeyCode::KeyS,
            left: KeyCode::KeyA,
            right: KeyCode::KeyD,
            sprint: KeyCode::ShiftLeft,
            jump: KeyCode::Space,
            crouch: KeyCode::KeyC,
            prone: KeyCode::KeyX,
            walk: KeyCode::CapsLock,
            check_hud: KeyCode::F1,
            interact: KeyCode::KeyF,
            inventory: KeyCode::Tab,
            rotate_item: KeyCode::KeyR,
            quick_use: KeySettings::default().quick_use,
            lean_left: KeySettings::default().lean_left,
            lean_right: KeySettings::default().lean_right,
            lean_smooth: KeySettings::default().lean_smooth,
            descend: KeyCode::ControlLeft,
            toggle_free_fly: KeyCode::F1,
            toggle_physics_debug: KeyCode::F2,
            toggle_overlay: KeyCode::F3,
            toggle_weather_panel: KeyCode::F4,
            toggle_character_panel: KeyCode::F5,
            toggle_spawn_panel: KeyCode::F8,
            toggle_vitals_panel: KeyCode::F9,
            toggle_vehicle_panel: KeyCode::F10,
            toggle_weapon_panel: KeyCode::F11,
            vehicle: VehicleKeys::default(),
            weapon: WeaponKeys::default(),
            aim: MouseButton::Right,
            map: KeyCode::KeyM,
            view: KeyCode::KeyV,
            screenshot: KeyCode::F12,
            summon_storm: KeyCode::F6,
            strike_lightning: KeyCode::F7,
            panel_up: KeyCode::ArrowUp,
            panel_down: KeyCode::ArrowDown,
            panel_left: KeyCode::ArrowLeft,
            panel_right: KeyCode::ArrowRight,
            panel_clear: KeyCode::Delete,
            panel_clear_all: KeyCode::Backspace,
            panel_accept: KeyCode::Enter,
            time_back: KeyCode::BracketLeft,
            time_forward: KeyCode::BracketRight,
            time_pause: KeyCode::KeyP,
            time_slower: KeyCode::Minus,
            time_faster: KeyCode::Equal,
            day_back: KeyCode::PageDown,
            day_forward: KeyCode::PageUp,
            weather_presets: [
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
                KeyCode::Digit5,
            ],
            weather_release: KeyCode::Digit0,
        }
    }
}

/// The debug panel that is open. The panels share the arrow keys, so
/// opening one closes the others.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenPanel {
    #[default]
    None,
    /// `weather::debug` (F4).
    Weather,
    /// `character::debug` (F5).
    Character,
    /// `inventory::debug` (F8).
    Spawn,
    /// `player::vitals::debug` (F9).
    Vitals,
    /// `vehicle::debug` (F10).
    Vehicle,
    /// `weapon::debug` (F11).
    Weapon,
}

/// Set while the keys drive a vehicle (`vehicle::controls`): from its
/// driving seat, or by the vehicle panel's debug drive. The vehicle keys
/// then act, and the keys they share with the player on foot do not move
/// the player.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Driving(pub bool);

/// What the vehicle keys ask this frame. All of it is empty unless
/// [`Driving`] is set.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VehicleActions {
    /// The throttle, brake and clutch keys are held.
    pub throttle: bool,
    pub brake: bool,
    pub clutch: bool,
    /// The steering keys: 1 left, -1 right, 0 neither or both.
    pub steer: f32,
    /// The shifter key is held, and how far the mouse moved while it was
    /// (counts: x right, y towards the player).
    pub shifter: bool,
    pub shift: Vec2,
    /// The ignition key is held.
    pub key: bool,
    /// The horn key is held.
    pub horn: bool,
    /// Pressed this frame.
    pub handbrake: bool,
    pub lights: bool,
    pub wipers: bool,
    pub indicator_left: bool,
    pub indicator_right: bool,
    pub front_axle: bool,
    pub range: bool,
}

/// What the weapon keys and the aim button ask this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WeaponActions {
    /// The key of the sling's weapon, or of the back's, was pressed.
    pub sling: bool,
    pub back: bool,
    /// The aim button is down, and was pressed this frame.
    pub aim: bool,
    pub aim_pressed: bool,
    /// Pressed this frame.
    pub fire_mode: bool,
    pub rear_sight: bool,
    pub front_sight: bool,
    pub fold_stock: bool,
    pub stock_length: bool,
}

/// Set while a screen that is not the pause menu needs the pointer (the
/// Gear screen): the cursor is free, the view does not turn and the
/// interact key does nothing, while the movement keys still move the
/// player.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointerFree(pub bool);

/// Action state for the current frame. Updated in `PreUpdate`.
#[derive(Resource, Default, Debug)]
pub struct Actions {
    /// Movement intent: `x` is right, `y` is forward. Length at most 1.
    pub movement: Vec2,
    /// Mouse motion in pixels this frame. Zero while the cursor is free.
    pub look: Vec2,
    pub sprint: bool,
    /// Jump (or free-fly up) is held.
    pub jump_held: bool,
    /// Elapsed time (seconds) of the most recent jump press, for buffering.
    /// The fixed-step controller clears it once the jump is used.
    pub jump_pressed_at: Option<f64>,
    /// The crouch key was let go without the wheel having been turned
    /// while it was down.
    pub crouch_tap: bool,
    /// Scroll wheel notches turned while the crouch key is held: up is
    /// positive. Zero while the key is up.
    pub crouch_scroll: f32,
    /// The prone key was pressed this frame.
    pub prone: bool,
    /// The walk key was pressed this frame.
    pub toggle_walk: bool,
    /// The HUD check key is down (and is not part of the free-fly chord).
    pub check_hud: bool,
    /// The interact key was pressed this frame.
    pub interact: bool,
    /// The interact key is down, and was let go this frame.
    pub interact_held: bool,
    pub interact_released: bool,
    /// The view key was pressed this frame.
    pub view: bool,
    /// Scroll wheel notches turned with neither the crouch key nor the
    /// map key held: up is positive. The selector panel's while it shows,
    /// otherwise the seated third-person camera's.
    pub scroll: f32,
    /// The inventory key was pressed this frame.
    pub toggle_inventory: bool,
    /// The rotate key was pressed this frame.
    pub rotate_item: bool,
    /// The Quick Use key pressed this frame: slot 0 for `1` to 9 for `0`.
    pub quick_use: Option<u8>,
    /// The lean keys are down, and were pressed this frame. Never at the
    /// wheel.
    pub lean_left: bool,
    pub lean_right: bool,
    pub lean_left_pressed: bool,
    pub lean_right_pressed: bool,
    /// The strafe keys while the smooth lean key is held: 1 right, -1
    /// left. `movement` has no sideways part meanwhile.
    pub lean_smooth: f32,
    /// The map key is down: the player is finding their way.
    pub map_held: bool,
    /// Free-fly down is held.
    pub descend: bool,
    pub toggle_free_fly: bool,
    pub toggle_physics_debug: bool,
    pub toggle_overlay: bool,
    pub toggle_weather_panel: bool,
    pub toggle_character_panel: bool,
    pub toggle_spawn_panel: bool,
    pub toggle_vitals_panel: bool,
    pub toggle_vehicle_panel: bool,
    pub toggle_weapon_panel: bool,
    /// The vehicle keys, while a vehicle is driven ([`Driving`]).
    pub vehicle: VehicleActions,
    /// The keys of a weapon. Never at the wheel or with the pointer free.
    pub weapon: WeaponActions,
    /// Scroll wheel notches turned while the map key is held: up is
    /// positive. Zero while the key is up.
    pub map_zoom: f32,
    pub summon_storm: bool,
    pub strike_lightning: bool,
    /// Debug panel arrows held: x left (-1) / right (1), y down (-1) /
    /// up (1). The panel repeats held keys itself.
    pub panel_axis: IVec2,
    pub panel_clear: bool,
    pub panel_clear_all: bool,
    pub panel_accept: bool,
    /// -1, 0 or 1 while `[` or `]` is held.
    pub time_scrub: f32,
    pub toggle_time_pause: bool,
    pub time_slower: bool,
    pub time_faster: bool,
    /// Whole days to jump this frame (PageUp / PageDown).
    pub day_step: i32,
    /// Weather preset key pressed this frame (index into the presets).
    pub weather_preset: Option<usize>,
    /// The weather release key was pressed this frame.
    pub weather_release: bool,
}

impl KeyBindings {
    /// True if `key` drives one of the fixed actions (free-fly descend,
    /// debug and time keys, Quick Use), so it cannot be rebound to
    /// another. The debug panels' keys are left out: they act only while
    /// a panel is open, and movement may well be bound to the arrows.
    pub fn is_fixed(&self, key: KeyCode) -> bool {
        [
            self.rotate_item,
            self.descend,
            self.toggle_free_fly,
            self.toggle_physics_debug,
            self.toggle_overlay,
            self.toggle_weather_panel,
            self.toggle_character_panel,
            self.toggle_spawn_panel,
            self.toggle_vitals_panel,
            self.toggle_vehicle_panel,
            self.toggle_weapon_panel,
            // The vehicle keys are left out: they act only at the wheel,
            // and there the keys on foot do not.
            self.map,
            self.view,
            self.screenshot,
            self.summon_storm,
            self.strike_lightning,
            self.time_back,
            self.time_forward,
            self.time_pause,
            self.time_slower,
            self.time_faster,
            self.day_back,
            self.day_forward,
        ]
        .contains(&key)
            || self.quick_use.contains(&key)
    }
}

/// Takes the rebindable keys from the settings.
pub(super) fn follow_settings(settings: Res<Settings>, mut bindings: ResMut<KeyBindings>) {
    let KeySettings {
        forward,
        back,
        left,
        right,
        sprint,
        jump,
        crouch,
        prone,
        walk,
        check_hud,
        interact,
        inventory,
        rotate_item,
        quick_use,
        lean_left,
        lean_right,
        lean_smooth,
    } = settings.controls.keys;
    let next = KeyBindings {
        vehicle: settings.controls.vehicle_keys,
        weapon: settings.controls.weapon_keys,
        forward,
        back,
        left,
        right,
        sprint,
        jump,
        crouch,
        prone,
        walk,
        check_hud,
        interact,
        inventory,
        rotate_item,
        quick_use,
        lean_left,
        lean_right,
        lean_smooth,
        ..bindings.clone()
    };
    bindings.set_if_neq(next);
}

/// What decides where the keys go this frame.
type Routing<'w> = (
    Res<'w, KeyBindings>,
    Res<'w, CursorGrab>,
    Res<'w, OpenPanel>,
    Res<'w, PointerFree>,
    Res<'w, Driving>,
);

pub(super) fn collect_actions(
    (keys, buttons): (Res<ButtonInput<KeyCode>>, Res<ButtonInput<MouseButton>>),
    (mouse_motion, mouse_scroll): (Res<AccumulatedMouseMotion>, Res<AccumulatedMouseScroll>),
    (bindings, grab, panel, pointer, driving): Routing,
    time: Res<Time>,
    play: Play,
    mut actions: ResMut<Actions>,
    (mut crouch_scrolled, mut chord): (Local<bool>, Local<bool>),
) {
    // The pause menu owns the keyboard and mouse while it is open, and
    // nothing is played before the loading screen lifts.
    if !play.running() {
        *actions = Actions {
            jump_pressed_at: actions.jump_pressed_at,
            ..default()
        };
        *crouch_scrolled = true;
        *chord = false;
        return;
    }
    let axis = |positive: KeyCode, negative: KeyCode| {
        keys.pressed(positive) as i8 as f32 - keys.pressed(negative) as i8 as f32
    };
    actions.movement = Vec2::new(
        axis(bindings.right, bindings.left),
        axis(bindings.forward, bindings.back),
    )
    .clamp_length_max(1.0);
    actions.look = if grab.0 {
        mouse_motion.delta
    } else {
        Vec2::ZERO
    };
    actions.sprint = keys.pressed(bindings.sprint);
    actions.jump_held = keys.pressed(bindings.jump);
    if keys.just_pressed(bindings.jump) && !driving.0 {
        actions.jump_pressed_at = Some(time.elapsed_secs_f64());
    }
    // At the wheel the vehicle keys act, and the player's own movement,
    // sprint and jump do not: the keys are the pedals'. The pointer is
    // not the gear lever's while a screen has it.
    actions.vehicle = VehicleActions::default();
    if driving.0 {
        let vehicle = &bindings.vehicle;
        let shifter = keys.pressed(vehicle.shifter) && !pointer.0;
        actions.vehicle = VehicleActions {
            throttle: keys.pressed(vehicle.throttle),
            brake: keys.pressed(vehicle.brake),
            clutch: keys.pressed(vehicle.clutch),
            steer: axis(vehicle.steer_left, vehicle.steer_right),
            shifter,
            shift: if shifter {
                std::mem::take(&mut actions.look)
            } else {
                Vec2::ZERO
            },
            key: keys.pressed(vehicle.ignition),
            horn: keys.pressed(vehicle.horn),
            handbrake: keys.just_pressed(vehicle.handbrake),
            lights: keys.just_pressed(vehicle.lights),
            wipers: keys.just_pressed(vehicle.wipers),
            indicator_left: keys.just_pressed(vehicle.indicator_left),
            indicator_right: keys.just_pressed(vehicle.indicator_right),
            front_axle: keys.just_pressed(vehicle.front_axle),
            range: keys.just_pressed(vehicle.range),
        };
        actions.movement = Vec2::ZERO;
        actions.sprint = false;
        actions.jump_held = false;
    }
    // Leaning is a body on foot's. With the smooth lean key held the
    // strafe keys lean and do not strafe.
    let on_foot = !driving.0;
    actions.lean_left = on_foot && keys.pressed(bindings.lean_left);
    actions.lean_right = on_foot && keys.pressed(bindings.lean_right);
    actions.lean_left_pressed = on_foot && keys.just_pressed(bindings.lean_left);
    actions.lean_right_pressed = on_foot && keys.just_pressed(bindings.lean_right);
    actions.lean_smooth = 0.0;
    if on_foot && keys.pressed(bindings.lean_smooth) {
        actions.lean_smooth = axis(bindings.right, bindings.left);
        actions.movement.x = 0.0;
    }
    // The wheel belongs to whichever key is held with it; turned on its
    // own it is `scroll`: the selector panel's, or a seated camera's.
    let notches = match mouse_scroll.unit {
        MouseScrollUnit::Line => mouse_scroll.delta.y,
        MouseScrollUnit::Pixel => mouse_scroll.delta.y / SCROLL_PIXELS_PER_NOTCH,
    };
    if keys.just_pressed(bindings.crouch) {
        *crouch_scrolled = false;
    }
    actions.crouch_scroll = if keys.pressed(bindings.crouch) {
        notches
    } else {
        0.0
    };
    *crouch_scrolled |= actions.crouch_scroll != 0.0;
    actions.crouch_tap = keys.just_released(bindings.crouch) && !*crouch_scrolled;
    actions.prone = keys.just_pressed(bindings.prone);
    actions.toggle_walk = keys.just_pressed(bindings.walk);
    actions.descend = keys.pressed(bindings.descend);
    // Shift and the free-fly key is a chord of its own: it is seen before
    // the key alone, and the key stays out of the HUD check until it is
    // let go.
    let shift = FREE_FLY_WITH.iter().any(|&key| keys.pressed(key));
    actions.toggle_free_fly = keys.just_pressed(bindings.toggle_free_fly) && shift;
    if actions.toggle_free_fly {
        *chord = true;
    } else if !keys.pressed(bindings.toggle_free_fly) {
        *chord = false;
    }
    actions.check_hud = keys.pressed(bindings.check_hud)
        && !(*chord && bindings.check_hud == bindings.toggle_free_fly);
    actions.interact = keys.just_pressed(bindings.interact) && !pointer.0;
    actions.interact_held = keys.pressed(bindings.interact) && !pointer.0;
    actions.interact_released = keys.just_released(bindings.interact) && !pointer.0;
    actions.view = keys.just_pressed(bindings.view) && !pointer.0;
    actions.toggle_inventory = keys.just_pressed(bindings.inventory);
    actions.rotate_item = keys.just_pressed(bindings.rotate_item);
    actions.quick_use = bindings
        .quick_use
        .iter()
        .position(|&key| keys.just_pressed(key))
        .map(|slot| slot as u8);
    // A weapon is a thing of the hands on foot, and the aim button is
    // the pointer's while a screen has it.
    let weapon = &bindings.weapon;
    let hands = on_foot && !pointer.0;
    let tapped = |key: KeyCode| hands && keys.just_pressed(key);
    actions.weapon = WeaponActions {
        sling: tapped(weapon.sling),
        back: tapped(weapon.back),
        aim: hands && grab.0 && buttons.pressed(bindings.aim),
        aim_pressed: hands && grab.0 && buttons.just_pressed(bindings.aim),
        fire_mode: tapped(weapon.fire_mode),
        rear_sight: tapped(weapon.rear_sight),
        front_sight: tapped(weapon.front_sight),
        fold_stock: tapped(weapon.fold_stock),
        stock_length: tapped(weapon.stock_length),
    };
    // A slot's key is the slot's, in play and in the Gear screen alike.
    if actions.quick_use.is_some_and(|slot| {
        [weapon.sling, weapon.back].contains(&bindings.quick_use[slot as usize])
    }) {
        actions.quick_use = None;
    }
    actions.toggle_physics_debug = keys.just_pressed(bindings.toggle_physics_debug);
    actions.toggle_overlay = keys.just_pressed(bindings.toggle_overlay);
    actions.toggle_weather_panel = keys.just_pressed(bindings.toggle_weather_panel);
    actions.toggle_character_panel = keys.just_pressed(bindings.toggle_character_panel);
    actions.toggle_spawn_panel = keys.just_pressed(bindings.toggle_spawn_panel);
    actions.toggle_vitals_panel = keys.just_pressed(bindings.toggle_vitals_panel);
    actions.toggle_vehicle_panel = keys.just_pressed(bindings.toggle_vehicle_panel);
    actions.toggle_weapon_panel = keys.just_pressed(bindings.toggle_weapon_panel);
    actions.map_held = keys.pressed(bindings.map);
    actions.map_zoom = if keys.pressed(bindings.map) {
        notches
    } else {
        0.0
    };
    actions.scroll = if keys.pressed(bindings.crouch) || keys.pressed(bindings.map) {
        0.0
    } else {
        notches
    };
    actions.summon_storm = keys.just_pressed(bindings.summon_storm);
    actions.strike_lightning = keys.just_pressed(bindings.strike_lightning);
    actions.panel_axis = IVec2::new(
        axis(bindings.panel_right, bindings.panel_left) as i32,
        axis(bindings.panel_up, bindings.panel_down) as i32,
    );
    actions.panel_clear = keys.just_pressed(bindings.panel_clear);
    actions.panel_clear_all = keys.just_pressed(bindings.panel_clear_all);
    actions.panel_accept = keys.just_pressed(bindings.panel_accept);
    actions.time_scrub = axis(bindings.time_forward, bindings.time_back);
    actions.toggle_time_pause = keys.just_pressed(bindings.time_pause);
    actions.time_slower = keys.just_pressed(bindings.time_slower);
    actions.time_faster = keys.just_pressed(bindings.time_faster);
    actions.day_step = keys.just_pressed(bindings.day_forward) as i32
        - keys.just_pressed(bindings.day_back) as i32;
    // The number keys are the weather's only while its panel is open, and
    // then they are not Quick Use.
    let weather = *panel == OpenPanel::Weather;
    actions.weather_preset = bindings
        .weather_presets
        .iter()
        .position(|&key| keys.just_pressed(key))
        .filter(|_| weather);
    actions.weather_release = weather && keys.just_pressed(bindings.weather_release);
    if weather {
        actions.quick_use = None;
    }
}
