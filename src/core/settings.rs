/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! User settings, loaded at startup from `assets/settings.ron` and written
//! back when the settings menu applies a change.
//!
//! `video`, `graphics`, `audio`, `controls` and `interface` are what the
//! settings menu shows; the other sections are development tuning, edited in the file
//! only.

use std::{fs, path::PathBuf};

use bevy::{asset::io::file::FileAssetReader, prelude::*};
use serde::{Deserialize, Serialize};

use super::quality::QualityLevels;
use crate::world::map::MapChoice;

/// Settings file, relative to the asset root.
const SETTINGS_FILE: &str = "settings.ron";

/// User-facing settings. Every field is optional in the file.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The character the player is: an id in `assets/data/characters.ron`.
    pub player_character: String,
    /// The map the game runs on. `WORMWOOD_MAP` overrides it.
    pub map: MapChoice,
    pub video: VideoSettings,
    pub graphics: GraphicsSettings,
    pub audio: AudioSettings,
    pub controls: ControlSettings,
    pub interface: InterfaceSettings,
    pub time: TimeSettings,
    pub sky: SkySettings,
    pub fog: FogSettings,
    pub grading: GradingSettings,
    pub wind: WindSettings,
    pub weather: WeatherSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            player_character: "char_male_01".to_owned(),
            map: default(),
            video: default(),
            graphics: default(),
            audio: default(),
            controls: default(),
            interface: default(),
            time: default(),
            sky: default(),
            fog: default(),
            grading: default(),
            wind: default(),
            weather: default(),
        }
    }
}

/// How the game window covers the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisplayMode {
    /// Exclusive fullscreen at the chosen resolution.
    Fullscreen,
    /// A window without decorations covering the monitor, at its resolution.
    Borderless,
    #[default]
    Windowed,
}

/// Display and view (the menu's Video tab).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoSettings {
    pub display_mode: DisplayMode,
    /// Window size, or the fullscreen video mode, in physical pixels.
    /// Borderless always uses the monitor's resolution.
    pub resolution: UVec2,
    pub vsync: bool,
    /// Vertical field of view in degrees.
    pub fov_degrees: f32,
    /// How much of the head's own motion the first-person view takes, 0
    /// to 1: 0 is a perfectly steady view, 1 the view from the head.
    pub head_motion: f32,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            display_mode: DisplayMode::Windowed,
            resolution: UVec2::new(1600, 900),
            vsync: true,
            fov_degrees: 75.0,
            head_motion: 0.35,
        }
    }
}

/// How lightning flashes are shown. `Reduced` and `Minimal` are for
/// photosensitive players: dimmer flashes, without the flicker of the
/// return strokes (`weather::storm::lightning::light`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlashLevel {
    #[default]
    Full,
    Reduced,
    Minimal,
}

impl FlashLevel {
    pub const ALL: [Self; 3] = [Self::Full, Self::Reduced, Self::Minimal];

    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "Full",
            Self::Reduced => "Reduced",
            Self::Minimal => "Minimal",
        }
    }
}

/// Rendering quality and image effects (the menu's Graphics tab).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphicsSettings {
    /// Quality tier of each feature; all equal is a preset.
    pub quality: QualityLevels,
    /// Temporal anti-aliasing. Off falls back to SMAA, which leaves the
    /// grass shimmering.
    pub taa: bool,
    pub bloom: bool,
    pub film_grain: bool,
    pub vignette: bool,
    /// How bright and how flickering lightning is shown.
    pub lightning_flashes: FlashLevel,
    /// Share of the window's pixels the 3D view renders at (0.5 to 1.0),
    /// scaled up to the window.
    pub render_scale: f32,
    /// Exposure offset in stops (-1 to 1).
    pub brightness: f32,
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            quality: QualityLevels::default(),
            taa: true,
            bloom: true,
            film_grain: true,
            vignette: true,
            lightning_flashes: FlashLevel::Full,
            render_scale: 1.0,
            brightness: 0.0,
        }
    }
}

/// The rebindable keys. Esc and the debug keys are fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeySettings {
    pub forward: KeyCode,
    pub back: KeyCode,
    pub left: KeyCode,
    pub right: KeyCode,
    pub sprint: KeyCode,
    pub jump: KeyCode,
    /// Tapped: crouch or stand. Held, the scroll wheel sets the height.
    pub crouch: KeyCode,
    pub prone: KeyCode,
    /// Switches the slow walk on and off.
    pub walk: KeyCode,
    /// Held or tapped, shows the parts of the HUD that are not always
    /// there, and the exact bearing.
    pub check_hud: KeyCode,
    /// Picks up what is under the crosshair; the key for most things.
    pub interact: KeyCode,
    /// Opens and closes the inventory.
    pub inventory: KeyCode,
    /// Turns what is being dragged in the inventory.
    pub rotate_item: KeyCode,
    /// The ten Quick Use keys, `1` to `0`.
    pub quick_use: [KeyCode; 10],
    /// Lean to the left and to the right while held (or, with
    /// `lean_toggle`, until pressed again).
    pub lean_left: KeyCode,
    pub lean_right: KeyCode,
    /// Held, the strafe keys lean by degrees and do not strafe.
    pub lean_smooth: KeyCode,
}

impl Default for KeySettings {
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
            quick_use: [
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4,
                KeyCode::Digit5,
                KeyCode::Digit6,
                KeyCode::Digit7,
                KeyCode::Digit8,
                KeyCode::Digit9,
                KeyCode::Digit0,
            ],
            lean_left: KeyCode::KeyQ,
            lean_right: KeyCode::KeyE,
            lean_smooth: KeyCode::AltLeft,
        }
    }
}

/// The keys of whoever drives a vehicle (handoff V5). They act only at
/// the wheel, so they may be keys that mean something else on foot. Bound
/// on the menu's Driving page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VehicleKeys {
    pub throttle: KeyCode,
    /// The foot brake. It never selects reverse.
    pub brake: KeyCode,
    pub steer_left: KeyCode,
    pub steer_right: KeyCode,
    /// The clutch pedal, down while held.
    pub clutch: KeyCode,
    /// Sets the handbrake, or lets it off.
    pub handbrake: KeyCode,
    /// Held, shows the gear lever's gate and gives the lever to the
    /// mouse.
    pub shifter: KeyCode,
    /// Tapped, the ignition on, or off if it is on; held with it on, the
    /// starter.
    pub ignition: KeyCode,
    /// Sounds while held.
    pub horn: KeyCode,
    /// Off, dim, bright.
    pub lights: KeyCode,
    pub wipers: KeyCode,
    pub indicator_left: KeyCode,
    pub indicator_right: KeyCode,
    /// The front axle's lever.
    pub front_axle: KeyCode,
    /// The range lever.
    pub range: KeyCode,
}

impl Default for VehicleKeys {
    fn default() -> Self {
        Self {
            throttle: KeyCode::KeyW,
            brake: KeyCode::KeyS,
            steer_left: KeyCode::KeyA,
            steer_right: KeyCode::KeyD,
            clutch: KeyCode::ShiftLeft,
            handbrake: KeyCode::Space,
            shifter: KeyCode::AltLeft,
            ignition: KeyCode::KeyI,
            horn: KeyCode::KeyH,
            lights: KeyCode::KeyL,
            // P is the debug clock's pause (CLAUDE.md, "Debug keys").
            wipers: KeyCode::KeyO,
            indicator_left: KeyCode::KeyQ,
            indicator_right: KeyCode::KeyE,
            front_axle: KeyCode::KeyG,
            range: KeyCode::KeyT,
        }
    }
}

/// What an action that takes either is bound to: a key or a mouse
/// button (handoff W3a). In `settings.ron`: `Key(KeyC)`, `Mouse(Right)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bind {
    Key(KeyCode),
    Mouse(MouseButton),
}

impl Bind {
    /// It is down.
    pub fn pressed(self, keys: &ButtonInput<KeyCode>, buttons: &ButtonInput<MouseButton>) -> bool {
        match self {
            Self::Key(key) => keys.pressed(key),
            Self::Mouse(button) => buttons.pressed(button),
        }
    }

    /// It went down this frame.
    pub fn just_pressed(
        self,
        keys: &ButtonInput<KeyCode>,
        buttons: &ButtonInput<MouseButton>,
    ) -> bool {
        match self {
            Self::Key(key) => keys.just_pressed(key),
            Self::Mouse(button) => buttons.just_pressed(button),
        }
    }
}

impl From<KeyCode> for Bind {
    fn from(key: KeyCode) -> Self {
        Self::Key(key)
    }
}

impl From<MouseButton> for Bind {
    fn from(button: MouseButton) -> Self {
        Self::Mouse(button)
    }
}

/// The keys of a weapon (handoff W3). They act on foot only. Bound on
/// the menu's Weapons page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeaponKeys {
    /// Brings up the weapon on the sling, or puts it away if it is up.
    pub sling: KeyCode,
    /// The same for the weapon on the back.
    pub back: KeyCode,
    /// Steps the selector of the weapon in the hands.
    pub fire_mode: KeyCode,
    /// Aims the weapon in the hands: a key or a mouse button.
    pub aim: Bind,
    /// The trigger of the weapon in the hands: a key or a mouse button
    /// (handoff W5).
    pub fire: Bind,
    /// Pulls the charging handle of the weapon in the hands and lets it
    /// go.
    pub charge: KeyCode,
    /// Changes the magazine of the weapon in the hands for the fullest
    /// one carried and keeps the old one (handoff W4b).
    pub reload: KeyCode,
    /// The same, faster: the old magazine is let fall.
    pub fast_reload: KeyCode,
    /// Takes the magazine out far enough to see how full it is.
    pub check_magazine: KeyCode,
    /// Draws the bolt back far enough to see into the chamber.
    pub check_chamber: KeyCode,
    /// Fold or unfold the stock, and draw it out or push it in.
    pub fold_stock: KeyCode,
    pub stock_length: KeyCode,
}

impl Default for WeaponKeys {
    fn default() -> Self {
        Self {
            // The Quick Use keys `2` and `3` are kept for these slots
            // (`inventory::storage::quick`).
            sling: KeyCode::Digit2,
            back: KeyCode::Digit3,
            fire_mode: KeyCode::KeyB,
            aim: Bind::Mouse(MouseButton::Right),
            fire: Bind::Mouse(MouseButton::Left),
            charge: KeyCode::KeyT,
            // R also turns what is dragged in the Gear screen, where no
            // weapon is worked. I is the ignition in the driving seat
            // only.
            reload: KeyCode::KeyR,
            fast_reload: KeyCode::KeyY,
            check_magazine: KeyCode::KeyU,
            check_chamber: KeyCode::KeyI,
            fold_stock: KeyCode::KeyJ,
            stock_length: KeyCode::KeyK,
        }
    }
}

/// Keys and mouse (the menu's Controls tab).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlSettings {
    pub keys: KeySettings,
    pub vehicle_keys: VehicleKeys,
    pub weapon_keys: WeaponKeys,
    /// Mouse look speed, 1.0 is the default rate.
    pub mouse_sensitivity: f32,
    pub invert_y: bool,
    /// The automatic clutch pulls a vehicle away and stops it whenever
    /// the driver's foot is off the clutch, not only while the shifter is
    /// held. Off, the clutch is the driver's but for the shifter.
    pub automatic_clutch_always: bool,
    /// The forward gears change by themselves, by the road speed and
    /// the throttle, and the throttle takes first out of neutral
    /// (`vehicle::controls::auto`); the brake key held at a standstill takes reverse,
    /// where it is the throttle, and the engine cannot be stalled. Off
    /// by default (Cody, after handoff V6).
    pub automatic_gearbox: bool,
    /// The hands help with a slide (handoff V6b): while the rear of a
    /// vehicle slips sideways and a steering key is held into the turn,
    /// the wheel goes no further that way and a little the other; a key
    /// held against the slide may turn the wheel as far as the slide
    /// goes. Off, a held key asks for its lock whatever the rear does.
    pub steering_help: bool,
    /// How far the gear lever goes for the mouse's travel while the
    /// shifter is held, 1.0 is the default rate.
    pub shifter_sensitivity: f32,
    /// The lean keys switch a lean on and off; off, they lean while held.
    pub lean_toggle: bool,
    /// The aim button switches aiming on and off; off, it aims while held.
    pub aim_toggle: bool,
    /// How much of the camera's own kick and roll a shot gives the view,
    /// 0 to 1 (handoff W5). It moves no bullet: the rifle kicks all the
    /// same.
    pub view_kick: f32,
}

impl Default for ControlSettings {
    fn default() -> Self {
        Self {
            keys: KeySettings::default(),
            vehicle_keys: VehicleKeys::default(),
            weapon_keys: WeaponKeys::default(),
            mouse_sensitivity: 1.0,
            invert_y: false,
            automatic_clutch_always: true,
            automatic_gearbox: false,
            steering_help: true,
            shifter_sensitivity: 1.0,
            lean_toggle: false,
            aim_toggle: false,
            view_kick: 1.0,
        }
    }
}

/// When a part of the HUD is on the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudVisibility {
    #[default]
    Always,
    /// Only while something calls for it: an event, a timer, a HUD check.
    Contextual,
    Off,
}

impl HudVisibility {
    pub const ALL: [Self; 3] = [Self::Always, Self::Contextual, Self::Off];

    pub fn label(self) -> &'static str {
        match self {
            Self::Always => "Always",
            Self::Contextual => "Contextual",
            Self::Off => "Off",
        }
    }
}

/// The mark at the aim point. It is drawn only while the look rests on
/// something that can be used (a door, a control, an item to pick up).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Crosshair {
    Off,
    #[default]
    Dot,
    Cross,
    DotCross,
}

impl Crosshair {
    pub const ALL: [Self; 4] = [Self::Off, Self::Dot, Self::Cross, Self::DotCross];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Dot => "Dot",
            Self::Cross => "Cross",
            Self::DotCross => "Dot and cross",
        }
    }

    pub fn dot(self) -> bool {
        matches!(self, Self::Dot | Self::DotCross)
    }

    pub fn cross(self) -> bool {
        matches!(self, Self::Cross | Self::DotCross)
    }
}

/// Where the interaction prompt sits about the aim point (handoff U1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InteractionPlacement {
    /// Centred, its top edge under the aim point.
    #[default]
    Below,
    /// Centred, its bottom edge over the aim point.
    Above,
    /// Right of and below the aim point, where it was before U1. What
    /// is being done and what came of it stay centred below.
    Offset,
}

impl InteractionPlacement {
    pub const ALL: [Self; 3] = [Self::Below, Self::Above, Self::Offset];

    pub fn label(self) -> &'static str {
        match self {
            Self::Below => "Below",
            Self::Above => "Above",
            Self::Offset => "Offset",
        }
    }
}

/// How much the vehicle condition panel says while a vehicle is
/// inspected (handoff U1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleCondition {
    /// What is missing and the fluid levels; a HUD check shows it all.
    #[default]
    Contextual,
    /// Every part and level.
    Full,
    /// Never, not on a HUD check either.
    Off,
}

impl VehicleCondition {
    pub const ALL: [Self; 3] = [Self::Contextual, Self::Full, Self::Off];

    pub fn label(self) -> &'static str {
        match self {
            Self::Contextual => "Contextual",
            Self::Full => "Full",
            Self::Off => "Off",
        }
    }
}

/// How much the weapon block says of the rounds in the weapon (handoff
/// W4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AmmoReadout {
    /// The count in the magazine and whether a round is chambered,
    /// always.
    #[default]
    Exact,
    /// Only what has been looked at: nothing until the magazine is
    /// loaded or checked, then how full it is in words, and nothing
    /// again once more than a few rounds have gone.
    Checked,
}

impl AmmoReadout {
    pub const ALL: [Self; 2] = [Self::Exact, Self::Checked];

    pub fn label(self) -> &'static str {
        match self {
            Self::Exact => "Exact",
            Self::Checked => "Checked",
        }
    }
}

/// The HUD (the menu's Interface tab; `docs/ui/WORMWOOD_UI_V3.md`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InterfaceSettings {
    /// Off hides the whole HUD and keeps the choices below as they are.
    pub show_hud: bool,
    /// Weather and clock, top left.
    pub status: HudVisibility,
    pub compass: HudVisibility,
    pub minimap: HudVisibility,
    pub weapon: HudVisibility,
    /// Size of the HUD, 0.8 to 1.3.
    pub hud_scale: f32,
    /// Opacity of the HUD, 0.5 to 1.
    pub hud_opacity: f32,
    /// The bearing in figures under the compass, always.
    pub exact_bearing: bool,
    pub interaction_prompts: bool,
    /// The mark at the aim point and its style. (`crosshair` was a
    /// checkbox before; a settings file that still has it is read
    /// without it.)
    pub aim_mark: Crosshair,
    /// Icons at full brightness on a dark backing.
    pub high_contrast_icons: bool,
    /// The game on the player's Discord profile (`src/app/presence`).
    pub discord_presence: bool,
    /// The strip with speed, gear and tell-tales shown while a vehicle is
    /// driven.
    pub driving_readout: bool,
    pub interaction_placement: InteractionPlacement,
    pub vehicle_condition: VehicleCondition,
    /// With Show HUD off, the shifter still shows while its key is held.
    pub shifter_with_hud_off: bool,
    /// What the weapon block says of the rounds in the weapon.
    pub ammo_readout: AmmoReadout,
}

impl Default for InterfaceSettings {
    fn default() -> Self {
        Self {
            show_hud: true,
            status: HudVisibility::Always,
            compass: HudVisibility::Always,
            minimap: HudVisibility::Always,
            weapon: HudVisibility::Contextual,
            hud_scale: 1.0,
            hud_opacity: 1.0,
            exact_bearing: false,
            interaction_prompts: true,
            aim_mark: Crosshair::Dot,
            high_contrast_icons: false,
            discord_presence: true,
            driving_readout: true,
            interaction_placement: InteractionPlacement::Below,
            vehicle_condition: VehicleCondition::Contextual,
            shifter_with_hud_off: false,
            ammo_readout: AmmoReadout::Exact,
        }
    }
}

/// 15 October in a common year (2026).
const DAY_OF_YEAR_15_OCTOBER: u32 = 288;

/// Where and when the world is, and how fast time runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeSettings {
    /// Real hours per game day.
    pub day_length_hours: f64,
    /// Observer latitude in degrees, north positive.
    pub latitude_deg: f64,
    /// Observer longitude in degrees, east positive.
    pub longitude_deg: f64,
    /// Local clock offset from UT, in hours.
    pub utc_offset_hours: f64,
    pub start_year: i32,
    /// 1-based day of the year.
    pub start_day_of_year: u32,
    /// Local clock time at start, in hours.
    pub start_hour: f64,
}

impl Default for TimeSettings {
    fn default() -> Self {
        // Polesia lowlands, northern Ukraine (docs/art-direction.md), on
        // 15 October, still on summer time (UTC+3 until late October).
        Self {
            day_length_hours: 8.0,
            latitude_deg: 51.0,
            longitude_deg: 30.1,
            utc_offset_hours: 3.0,
            start_year: 2026,
            start_day_of_year: DAY_OF_YEAR_15_OCTOBER,
            start_hour: 9.0,
        }
    }
}

/// Artistic controls for the sky. Physical defaults are 1.0.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkySettings {
    /// Multiplier on the moon's direct light.
    pub moonlight_multiplier: f32,
    /// Multiplier on star brightness.
    pub star_brightness: f32,
    /// Drawn size of the sun disc relative to its true 0.53°. The real disc
    /// is only a few pixels at game field-of-view, while the eye sees it
    /// larger through glare. Total light is unchanged (the disc dims as it
    /// grows); lighting and shadow softness always use the true size.
    pub sun_disc_scale: f32,
    /// Drawn size of the moon disc relative to its true 0.5°. Surface
    /// brightness is kept, so the moon shows more detail as it grows.
    pub moon_disc_scale: f32,
}

impl Default for SkySettings {
    fn default() -> Self {
        Self {
            moonlight_multiplier: 1.0,
            star_brightness: 1.0,
            sun_disc_scale: 3.0,
            moon_disc_scale: 3.0,
        }
    }
}

/// Ground mist and haze (see `sky::fog`). Visibilities are meteorological
/// (5% contrast) at the ground; the time of day blends between them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FogSettings {
    pub enabled: bool,
    /// Visibility in the densest mist, around sunrise, metres.
    pub dawn_visibility_m: f32,
    /// Visibility in the evening mist, half an hour after sunset, metres.
    pub dusk_visibility_m: f32,
    /// Scale height of the mist layer: density falls by e every this many
    /// metres of altitude.
    pub mist_height_m: f32,
    /// Visibility in the haze that stays all day, metres.
    pub haze_visibility_m: f32,
    /// Scale height of the haze layer, metres.
    pub haze_height_m: f32,
}

impl Default for FogSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            dawn_visibility_m: 300.0,
            dusk_visibility_m: 800.0,
            mist_height_m: 30.0,
            haze_visibility_m: 15_000.0,
            haze_height_m: 100.0,
        }
    }
}

/// Colour grading and lens effects (see `render::grading`). The look is
/// set in `docs/art-direction.md`: if an effect is noticeable as an
/// effect, it is too strong. The grain and vignette switches are in
/// [`GraphicsSettings`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GradingSettings {
    /// Saturation before the tone curve (1 is unchanged).
    pub saturation: f32,
    /// White balance: shift of the CIE x chromaticity, negative is cooler
    /// (0 is D65).
    pub temperature: f32,
    /// Contrast before the tone curve (1 is unchanged). Bevy pivots it at
    /// 0.5 in scene light, so below 1 it also lifts black.
    pub contrast: f32,
    /// Standard deviation of the grain in display-encoded mid-grey (0.0 to
    /// 0.1).
    pub grain_strength: f32,
    /// Darkening in the corners (0 none, 1 black).
    pub vignette_strength: f32,
}

impl Default for GradingSettings {
    fn default() -> Self {
        Self {
            saturation: 0.9,
            temperature: -0.005,
            contrast: 1.0,
            grain_strength: 0.006,
            vignette_strength: 0.15,
        }
    }
}

/// The wind at the start (see `world::wind`); stage 04 weather takes over.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindSettings {
    /// Where the wind comes from, degrees clockwise from north (270 is a
    /// westerly).
    pub from_degrees: f32,
    /// Mean wind speed at 2 m above the ground, m/s.
    pub speed: f32,
    /// Gust strength: 0 is steady, 1 doubles the speed in the strongest
    /// gusts.
    pub gustiness: f32,
}

impl Default for WindSettings {
    fn default() -> Self {
        // A fresh west-north-westerly, typical of an October afternoon on
        // the Polesian plain (about 4 to 5 m/s at 10 m).
        Self {
            from_degrees: 290.0,
            speed: 3.0,
            gustiness: 0.5,
        }
    }
}

/// Sound volumes (the menu's Audio tab), perceptual: 0 is silent, 1 full
/// volume (see `audio::engine`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub master: f32,
    pub ambience: f32,
    pub weather: f32,
    pub effects: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            master: 0.8,
            ambience: 1.0,
            weather: 1.0,
            effects: 1.0,
        }
    }
}

/// The weather simulation (see `weather::simulation`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherSettings {
    /// Seed of the weather: the same seed and date give the same weather.
    pub seed: u64,
    /// Factor on the opacity of rain streaks (1 is as tuned).
    pub rain_opacity: f32,
}

impl Default for WeatherSettings {
    fn default() -> Self {
        Self {
            seed: 1986,
            rain_opacity: 1.0,
        }
    }
}

impl Settings {
    /// Path of the settings file inside Bevy's asset folder.
    pub fn path() -> PathBuf {
        FileAssetReader::get_base_path()
            .join("assets")
            .join(SETTINGS_FILE)
    }

    /// Loads the settings file if present. A missing file gives defaults; a
    /// malformed one logs a warning and also gives defaults.
    ///
    /// This runs synchronously before the app starts because the window and
    /// several plugins need the values at build time.
    pub fn load() -> Self {
        let path = Self::path();
        match fs::read_to_string(&path) {
            Ok(text) => match ron::from_str(&text) {
                Ok(settings) => settings,
                Err(err) => {
                    warn!("ignoring {}: {err}", path.display());
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    /// Writes the settings file, every field included. A failure is logged
    /// and returned as a sentence the menu can show; the game keeps
    /// running with the settings in memory.
    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::path())
    }

    /// [`Self::save`] to a given file.
    pub fn save_to(&self, path: &std::path::Path) -> Result<(), String> {
        let text =
            ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).map_err(|err| {
                warn!("could not write settings: {err}");
                format!("Settings could not be saved: {err}.")
            })?;
        fs::write(path, text).map_err(|err| {
            warn!("could not write {}: {err}", path.display());
            format!("Settings could not be saved: {err}.")
        })?;
        info!("settings saved to {}", path.display());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::core::GraphicsQuality;

    #[test]
    fn partial_file_keeps_defaults() {
        let settings: Settings = ron::from_str("(graphics: (quality: (grass: Ultra)))").unwrap();
        assert_eq!(settings.graphics.quality.grass, GraphicsQuality::Ultra);
        assert_eq!(settings.graphics.quality.fog, GraphicsQuality::High);
        assert_eq!(settings.video, VideoSettings::default());
    }

    #[test]
    fn example_file_parses() {
        let text = include_str!("../../assets/settings.example.ron");
        let settings: Settings = ron::from_str(text).unwrap();
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn saved_file_reads_back() {
        let mut settings = Settings::default();
        settings.controls.keys.jump = KeyCode::KeyF;
        settings.video.display_mode = DisplayMode::Borderless;
        settings.graphics.quality.shadows = GraphicsQuality::Low;
        let text =
            ron::ser::to_string_pretty(&settings, ron::ser::PrettyConfig::default()).unwrap();
        assert_eq!(ron::from_str::<Settings>(&text).unwrap(), settings);
    }

    /// A file written before handoff U1 has none of its three fields.
    #[test]
    fn a_file_without_the_u1_fields_takes_their_defaults() {
        let settings: Settings =
            ron::from_str("(interface: (show_hud: true, aim_mark: Cross, driving_readout: false))")
                .unwrap();
        let interface = &settings.interface;
        assert_eq!(interface.interaction_placement, InteractionPlacement::Below);
        assert_eq!(interface.vehicle_condition, VehicleCondition::Contextual);
        assert!(!interface.shifter_with_hud_off);
        // What the file did say is kept.
        assert_eq!(interface.aim_mark, Crosshair::Cross);
        assert!(!interface.driving_readout);
    }

    #[test]
    fn old_top_level_fields_are_ignored() {
        let settings: Settings = ron::from_str("(quality: Ultra, vsync: false)").unwrap();
        assert_eq!(settings, Settings::default());
    }
}
