/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The options of the settings pages: what each is called, what kind of
//! control it has, what it shows and how it changes the settings.

use bevy::{
    prelude::*,
    window::{Monitor, PrimaryMonitor},
};

use crate::{
    core::{
        AmmoReadout, Crosshair, DisplayMode, FlashLevel, GraphicsQuality, HudVisibility,
        InteractionPlacement, QualityLevels, Settings, VehicleCondition,
    },
    render::scale::MIN_RENDER_SCALE,
};

/// Field of view range and step, degrees.
const FOV: (f32, f32, f32) = (60.0, 110.0, 5.0);
/// Render scale range and step.
const RENDER_SCALE: (f32, f32, f32) = (MIN_RENDER_SCALE, 1.0, 0.05);
/// Brightness range and step, stops.
const BRIGHTNESS: (f32, f32, f32) = (-1.0, 1.0, 0.1);
/// Volume, head motion: range and step (0 to 1).
const SHARE: (f32, f32, f32) = (0.0, 1.0, 0.05);
/// Mouse sensitivity range and step.
const SENSITIVITY: (f32, f32, f32) = (0.2, 3.0, 0.1);
/// HUD scale and opacity: range and step.
const HUD_SCALE: (f32, f32, f32) = (0.8, 1.3, 0.05);
const HUD_OPACITY: (f32, f32, f32) = (0.5, 1.0, 0.05);
/// Smallest resolution offered.
const MIN_RESOLUTION: UVec2 = UVec2::new(1280, 720);
/// The most resolutions a list offers: the largest are kept.
const MAX_RESOLUTIONS: usize = 20;
/// Offered when the monitor does not list its modes.
const FALLBACK_RESOLUTIONS: [UVec2; 5] = [
    UVec2::new(1280, 720),
    UVec2::new(1600, 900),
    UVec2::new(1920, 1080),
    UVec2::new(2560, 1440),
    UVec2::new(3840, 2160),
];
const DISPLAY_MODES: [DisplayMode; 3] = [
    DisplayMode::Fullscreen,
    DisplayMode::Borderless,
    DisplayMode::Windowed,
];

/// One option in the settings menu.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    DisplayMode,
    Resolution,
    Vsync,
    Fov,
    HeadMotion,
    Preset,
    Textures,
    Shadows,
    Grass,
    Fog,
    Clouds,
    Weather,
    Water,
    Taa,
    Bloom,
    FilmGrain,
    Vignette,
    LightningFlashes,
    RenderScale,
    Brightness,
    MasterVolume,
    AmbienceVolume,
    WeatherVolume,
    EffectsVolume,
    Sensitivity,
    InvertY,
    LeanToggle,
    AimToggle,
    ViewKick,
    HudStatus,
    HudCompass,
    HudMinimap,
    HudWeapon,
    ShowHud,
    HudScale,
    HudOpacity,
    ExactBearing,
    InteractionPrompts,
    Crosshair,
    HighContrastIcons,
    DiscordPresence,
    AutomaticClutch,
    AutomaticGearbox,
    SteeringHelp,
    ShifterSensitivity,
    DrivingReadout,
    InteractionPlacement,
    VehicleCondition,
    ShifterWithHudOff,
    AmmoReadout,
}

/// The kind of control an option has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    /// A short list stepped through with two arrows.
    Stepper,
    /// Yes or no.
    Check,
    /// A range: its ends and the grid its values lie on.
    Slider { min: f32, max: f32, step: f32 },
    /// A longer list, opened to choose from.
    List,
}

/// Resolutions the primary monitor offers, smallest first.
#[derive(Resource, Default, Debug)]
pub struct Resolutions(pub Vec<UVec2>);

impl Resolutions {
    pub fn from_monitor(monitor: Option<&Monitor>) -> Self {
        let mut sizes: Vec<UVec2> = monitor
            .map(|m| {
                m.video_modes
                    .iter()
                    .map(|mode| mode.physical_size)
                    .filter(|size| size.cmpge(MIN_RESOLUTION).all())
                    .collect()
            })
            .unwrap_or_default();
        if sizes.is_empty() {
            sizes = FALLBACK_RESOLUTIONS.to_vec();
        }
        sizes.sort_by_key(|size| (size.x * size.y, size.x));
        sizes.dedup();
        let extra = sizes.len().saturating_sub(MAX_RESOLUTIONS);
        sizes.drain(..extra);
        Self(sizes)
    }
}

/// Fills [`Resolutions`] when the settings screen opens.
pub(super) fn list_resolutions(
    mut commands: Commands,
    monitors: Query<&Monitor, With<PrimaryMonitor>>,
) {
    commands.insert_resource(Resolutions::from_monitor(monitors.single().ok()));
}

fn resolution_name(size: UVec2) -> String {
    format!("{} \u{d7} {}", size.x, size.y)
}

impl Choice {
    pub fn label(self) -> &'static str {
        match self {
            Self::DisplayMode => "Display mode",
            Self::Resolution => "Resolution",
            Self::Vsync => "VSync",
            Self::Fov => "Field of view",
            Self::HeadMotion => "Head motion",
            Self::Preset => "Preset",
            Self::Textures => "Textures",
            Self::Shadows => "Shadows",
            Self::Grass => "Grass",
            Self::Fog => "Fog and sky",
            Self::Clouds => "Clouds",
            Self::Weather => "Rain",
            Self::Water => "Water",
            Self::Taa => "Temporal AA",
            Self::Bloom => "Bloom",
            Self::FilmGrain => "Film grain",
            Self::Vignette => "Vignette",
            Self::LightningFlashes => "Lightning flashes",
            Self::RenderScale => "Render scale",
            Self::Brightness => "Brightness",
            Self::MasterVolume => "Master",
            Self::AmbienceVolume => "Ambience",
            Self::WeatherVolume => "Weather",
            Self::EffectsVolume => "Effects",
            Self::Sensitivity => "Mouse sensitivity",
            Self::InvertY => "Invert Y",
            Self::LeanToggle => "Lean toggle",
            Self::AimToggle => "Aim toggle",
            Self::ViewKick => "View kick",
            Self::HudStatus => "Weather and clock",
            Self::HudCompass => "Compass",
            Self::HudMinimap => "Minimap",
            Self::HudWeapon => "Weapon",
            Self::ShowHud => "Show HUD",
            Self::HudScale => "HUD scale",
            Self::HudOpacity => "HUD opacity",
            Self::ExactBearing => "Exact bearing",
            Self::AutomaticClutch => "Automatic clutch",
            Self::AutomaticGearbox => "Automatic gearbox",
            Self::SteeringHelp => "Steering help",
            Self::ShifterSensitivity => "Shifter sensitivity",
            Self::DrivingReadout => "Driving readout",
            Self::InteractionPrompts => "Interaction prompts",
            Self::Crosshair => "Crosshair",
            Self::InteractionPlacement => "Interaction placement",
            Self::VehicleCondition => "Vehicle condition",
            Self::AmmoReadout => "Ammunition readout",
            Self::ShifterWithHudOff => "Shifter with HUD off",
            Self::HighContrastIcons => "High contrast icons",
            Self::DiscordPresence => "Discord status",
        }
    }

    /// One short line about the option, shown while it has the focus.
    pub fn help(self, s: &Settings) -> &'static str {
        match self {
            Self::DisplayMode => "Fullscreen, a borderless window over the desktop, or a window.",
            Self::Resolution if s.video.display_mode == DisplayMode::Borderless => {
                "Borderless always uses the desktop resolution."
            }
            Self::Resolution => "The size of the window, or of the fullscreen picture.",
            Self::Vsync => "Waits for the display before showing a frame. Stops tearing.",
            Self::Fov => "How wide the view is, top to bottom.",
            Self::HeadMotion => "How much the view moves with the head. 0% is perfectly steady.",
            Self::Preset => "Change all six quality settings together.",
            Self::Textures => "Texture resolution. Ultra uses the full size.",
            Self::Shadows => "Shadow resolution and reach.",
            Self::Grass => "How dense the grass is and how far it is drawn.",
            Self::Fog => "Detail of the fog, the haze and the sky.",
            Self::Clouds => "Detail of the clouds.",
            Self::Weather => "How much rain is drawn.",
            Self::Water => "Reflections and detail of the river and the brook.",
            Self::Taa => "Smooths edges over time. Off leaves the grass shimmering.",
            Self::Bloom => "A soft glow around bright light.",
            Self::FilmGrain => "A fine grain over the picture.",
            Self::Vignette => "Slightly darker corners.",
            Self::LightningFlashes => "Reduced and Minimal dim lightning and take out its flicker.",
            Self::RenderScale => "Draws the world at a share of the resolution, for speed.",
            Self::Brightness => "Exposure, in stops. 0.0 EV is as intended.",
            Self::MasterVolume => "The volume of everything.",
            Self::AmbienceVolume => "Birds, leaves and the land around.",
            Self::WeatherVolume => "Wind, rain and thunder.",
            Self::EffectsVolume => "Everything else that makes a sound.",
            Self::Sensitivity => "How fast the view turns with the mouse.",
            Self::InvertY => "Moving the mouse up looks down.",
            Self::LeanToggle => "A lean key leans until it is pressed again, not while held.",
            Self::ViewKick => {
                "How much a shot kicks and rolls the view. The rifle kicks the same at 0%."
            }
            Self::AimToggle => {
                "The right mouse button aims until it is pressed again, not while held."
            }
            Self::HudStatus => {
                "Contextual shows time and weather on a weather change or HUD check."
            }
            Self::HudCompass => {
                "Contextual shows the compass while finding the way or on a HUD check."
            }
            Self::HudMinimap => {
                "Contextual shows the map while the map key is held or on a HUD check."
            }
            Self::HudWeapon => {
                "Contextual shows the weapon on a shot, a reload, a mode change or a HUD check."
            }
            Self::ShowHud => "Hides the whole HUD and keeps every other choice.",
            Self::InteractionPlacement => {
                "Where actions sit about the aim point. Below keeps what you look at in view."
            }
            Self::VehicleCondition => {
                "Contextual shows what is missing and the fluid levels while a vehicle is \
                 inspected; a HUD check shows the fitted parts too."
            }
            Self::ShifterWithHudOff => {
                "Shows the shifter while its key is held even with Show HUD off."
            }
            Self::AmmoReadout => {
                "Exact counts the rounds in the magazine. Checked shows only what you have \
                 looked at, in words, and forgets it after a few shots."
            }
            Self::HudScale => "The size of the HUD.",
            Self::HudOpacity => "How solid the HUD is drawn.",
            Self::ExactBearing => "Always shows the bearing in figures under the compass.",
            Self::AutomaticClutch => {
                "The clutch works itself whenever your foot is off the pedal. Off, only while \
                 the shifter is held: pulling away and stopping are yours."
            }
            Self::AutomaticGearbox => {
                "The forward gears change by themselves, and the throttle takes first out \
                 of neutral. Hold the brake key at a standstill for reverse. \
                 The engine cannot be stalled."
            }
            Self::SteeringHelp => {
                "When the tail slides, a steering key held into the turn turns the wheel \
                 no further and a little the other way, and a key held against the slide \
                 may turn it as far as the slide goes. Off, the keys are all yours."
            }
            Self::ShifterSensitivity => {
                "How far the gear lever goes for the mouse's travel while the shifter is held."
            }
            Self::DrivingReadout => "Speed, gear and tell-tales while you drive.",
            Self::InteractionPrompts => "Shows the key and the action for what can be used.",
            Self::Crosshair => {
                "The mark at the centre of the view while something there can be used: \
                 a dot, a cross, or both."
            }
            Self::HighContrastIcons => "Draws HUD icons at full brightness on a dark backing.",
            Self::DiscordPresence => {
                "Shows the game, the time played and how you are doing on Discord."
            }
        }
    }

    pub fn control(self) -> Control {
        let slider = |(min, max, step): (f32, f32, f32)| Control::Slider { min, max, step };
        match self {
            Self::DisplayMode | Self::Resolution => Control::List,
            Self::Vsync
            | Self::Taa
            | Self::Bloom
            | Self::FilmGrain
            | Self::Vignette
            | Self::InvertY
            | Self::LeanToggle
            | Self::AimToggle
            | Self::ShowHud
            | Self::ExactBearing
            | Self::InteractionPrompts
            | Self::AutomaticClutch
            | Self::AutomaticGearbox
            | Self::SteeringHelp
            | Self::DrivingReadout
            | Self::ShifterWithHudOff
            | Self::HighContrastIcons
            | Self::DiscordPresence => Control::Check,
            Self::Fov => slider(FOV),
            Self::RenderScale => slider(RENDER_SCALE),
            Self::Brightness => slider(BRIGHTNESS),
            Self::HeadMotion
            | Self::ViewKick
            | Self::MasterVolume
            | Self::AmbienceVolume
            | Self::WeatherVolume
            | Self::EffectsVolume => slider(SHARE),
            Self::Sensitivity | Self::ShifterSensitivity => slider(SENSITIVITY),
            Self::HudScale => slider(HUD_SCALE),
            Self::HudOpacity => slider(HUD_OPACITY),
            Self::Preset
            | Self::Textures
            | Self::Shadows
            | Self::Grass
            | Self::Fog
            | Self::Clouds
            | Self::Weather
            | Self::Water
            | Self::LightningFlashes
            | Self::HudStatus
            | Self::HudCompass
            | Self::HudMinimap
            | Self::HudWeapon
            | Self::Crosshair
            | Self::InteractionPlacement
            | Self::VehicleCondition
            | Self::AmmoReadout => Control::Stepper,
        }
    }

    /// The shown value.
    pub fn value(self, s: &Settings) -> String {
        match self {
            Self::DisplayMode => format!("{:?}", s.video.display_mode),
            Self::Resolution if s.video.display_mode == DisplayMode::Borderless => "Desktop".into(),
            Self::Resolution => resolution_name(s.video.resolution),
            Self::Fov => format!("{:.0}\u{b0}", s.video.fov_degrees),
            Self::Preset => s
                .graphics
                .quality
                .preset()
                .map_or("Custom".into(), |tier| tier.to_string()),
            Self::Textures => s.graphics.quality.textures.to_string(),
            Self::Shadows => s.graphics.quality.shadows.to_string(),
            Self::Grass => s.graphics.quality.grass.to_string(),
            Self::Fog => s.graphics.quality.fog.to_string(),
            Self::Clouds => s.graphics.quality.clouds.to_string(),
            Self::Weather => s.graphics.quality.weather.to_string(),
            Self::Water => s.graphics.quality.water.to_string(),
            Self::LightningFlashes => s.graphics.lightning_flashes.label().into(),
            Self::Brightness => {
                // No "-0.0".
                let stops = (s.graphics.brightness * 10.0).round() / 10.0;
                if stops == 0.0 {
                    "0.0 EV".into()
                } else {
                    format!("{stops:+.1} EV")
                }
            }
            Self::Sensitivity => format!("{:.1}", s.controls.mouse_sensitivity),
            Self::ShifterSensitivity => format!("{:.1}", s.controls.shifter_sensitivity),
            Self::HudStatus => s.interface.status.label().into(),
            Self::HudCompass => s.interface.compass.label().into(),
            Self::HudMinimap => s.interface.minimap.label().into(),
            Self::HudWeapon => s.interface.weapon.label().into(),
            Self::Crosshair => s.interface.aim_mark.label().into(),
            Self::InteractionPlacement => s.interface.interaction_placement.label().into(),
            Self::VehicleCondition => s.interface.vehicle_condition.label().into(),
            Self::AmmoReadout => s.interface.ammo_readout.label().into(),
            Self::HeadMotion
            | Self::ViewKick
            | Self::RenderScale
            | Self::MasterVolume
            | Self::AmbienceVolume
            | Self::WeatherVolume
            | Self::EffectsVolume
            | Self::HudScale
            | Self::HudOpacity => format!("{:.0}%", self.number(s) * 100.0),
            _ => String::new(),
        }
    }

    /// Borderless always runs at the desktop resolution.
    pub fn enabled(self, s: &Settings) -> bool {
        !(self == Self::Resolution && s.video.display_mode == DisplayMode::Borderless)
    }

    fn flag(self, s: &mut Settings) -> Option<&mut bool> {
        Some(match self {
            Self::Vsync => &mut s.video.vsync,
            Self::Taa => &mut s.graphics.taa,
            Self::Bloom => &mut s.graphics.bloom,
            Self::FilmGrain => &mut s.graphics.film_grain,
            Self::Vignette => &mut s.graphics.vignette,
            Self::InvertY => &mut s.controls.invert_y,
            Self::LeanToggle => &mut s.controls.lean_toggle,
            Self::AimToggle => &mut s.controls.aim_toggle,
            Self::ShowHud => &mut s.interface.show_hud,
            Self::ExactBearing => &mut s.interface.exact_bearing,
            Self::AutomaticClutch => &mut s.controls.automatic_clutch_always,
            Self::AutomaticGearbox => &mut s.controls.automatic_gearbox,
            Self::SteeringHelp => &mut s.controls.steering_help,
            Self::DrivingReadout => &mut s.interface.driving_readout,
            Self::ShifterWithHudOff => &mut s.interface.shifter_with_hud_off,
            Self::InteractionPrompts => &mut s.interface.interaction_prompts,
            Self::HighContrastIcons => &mut s.interface.high_contrast_icons,
            Self::DiscordPresence => &mut s.interface.discord_presence,
            _ => return None,
        })
    }

    fn field(self, s: &mut Settings) -> Option<&mut f32> {
        Some(match self {
            Self::Fov => &mut s.video.fov_degrees,
            Self::HeadMotion => &mut s.video.head_motion,
            Self::ViewKick => &mut s.controls.view_kick,
            Self::RenderScale => &mut s.graphics.render_scale,
            Self::Brightness => &mut s.graphics.brightness,
            Self::MasterVolume => &mut s.audio.master,
            Self::AmbienceVolume => &mut s.audio.ambience,
            Self::WeatherVolume => &mut s.audio.weather,
            Self::EffectsVolume => &mut s.audio.effects,
            Self::Sensitivity => &mut s.controls.mouse_sensitivity,
            Self::ShifterSensitivity => &mut s.controls.shifter_sensitivity,
            Self::HudScale => &mut s.interface.hud_scale,
            Self::HudOpacity => &mut s.interface.hud_opacity,
            _ => return None,
        })
    }

    fn visibility(self, s: &mut Settings) -> Option<&mut HudVisibility> {
        Some(match self {
            Self::HudStatus => &mut s.interface.status,
            Self::HudCompass => &mut s.interface.compass,
            Self::HudMinimap => &mut s.interface.minimap,
            Self::HudWeapon => &mut s.interface.weapon,
            _ => return None,
        })
    }

    /// Whether a checkbox is ticked.
    pub fn checked(self, s: &Settings) -> bool {
        self.flag(&mut s.clone()).is_some_and(|flag| *flag)
    }

    pub fn toggle(self, s: &mut Settings) {
        if let Some(flag) = self.flag(s) {
            *flag = !*flag;
        }
    }

    /// Where a slider stands.
    pub fn number(self, s: &Settings) -> f32 {
        self.field(&mut s.clone()).map_or(0.0, |field| *field)
    }

    /// Sets a slider's value, on its grid and inside its range.
    pub fn set_number(self, s: &mut Settings, value: f32) {
        let Control::Slider { min, max, step } = self.control() else {
            return;
        };
        if let Some(field) = self.field(s) {
            *field = (min + ((value - min) / step).round() * step).clamp(min, max);
        }
    }

    /// What a list offers.
    pub fn items(self, resolutions: &[UVec2]) -> Vec<String> {
        match self {
            Self::DisplayMode => DISPLAY_MODES
                .iter()
                .map(|mode| format!("{mode:?}"))
                .collect(),
            Self::Resolution => resolutions
                .iter()
                .map(|&size| resolution_name(size))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Which of a list's items is in effect.
    pub fn chosen(self, s: &Settings, resolutions: &[UVec2]) -> Option<usize> {
        match self {
            Self::DisplayMode => DISPLAY_MODES
                .iter()
                .position(|&mode| mode == s.video.display_mode),
            Self::Resolution => resolutions
                .iter()
                .position(|&size| size == s.video.resolution),
            _ => None,
        }
    }

    /// Takes an item of a list.
    pub fn choose(self, s: &mut Settings, item: usize, resolutions: &[UVec2]) {
        match self {
            Self::DisplayMode => {
                if let Some(&mode) = DISPLAY_MODES.get(item) {
                    s.video.display_mode = mode;
                }
            }
            Self::Resolution => {
                if let Some(&size) = resolutions.get(item) {
                    s.video.resolution = size;
                }
            }
            _ => {}
        }
    }

    /// Steps the option one value back (`-1`) or on (`1`): the arrows of a
    /// stepper, left and right on a slider or a list.
    pub fn step(self, s: &mut Settings, delta: i32, resolutions: &[UVec2]) {
        if let Control::Slider { min, max, step } = self.control() {
            let value = step_number(self.number(s), delta, (min, max, step));
            self.set_number(s, value);
            return;
        }
        if self.control() == Control::Check {
            self.toggle(s);
            return;
        }
        if let Some(visibility) = self.visibility(s) {
            *visibility = cycle(&HudVisibility::ALL, *visibility, delta);
            return;
        }
        if self == Self::Crosshair {
            s.interface.aim_mark = cycle(&Crosshair::ALL, s.interface.aim_mark, delta);
            return;
        }
        if self == Self::InteractionPlacement {
            let interface = &mut s.interface;
            interface.interaction_placement = cycle(
                &InteractionPlacement::ALL,
                interface.interaction_placement,
                delta,
            );
            return;
        }
        if self == Self::VehicleCondition {
            let interface = &mut s.interface;
            interface.vehicle_condition =
                cycle(&VehicleCondition::ALL, interface.vehicle_condition, delta);
            return;
        }
        if self == Self::AmmoReadout {
            let interface = &mut s.interface;
            interface.ammo_readout = cycle(&AmmoReadout::ALL, interface.ammo_readout, delta);
            return;
        }
        let quality = &mut s.graphics.quality;
        match self {
            Self::DisplayMode => {
                s.video.display_mode = cycle(&DISPLAY_MODES, s.video.display_mode, delta);
            }
            Self::Resolution => {
                s.video.resolution = step_resolution(resolutions, s.video.resolution, delta);
            }
            Self::Preset => *quality = step_preset(*quality, delta),
            Self::Textures => quality.textures = cycle_tier(quality.textures, delta),
            Self::Shadows => quality.shadows = cycle_tier(quality.shadows, delta),
            Self::Grass => quality.grass = cycle_tier(quality.grass, delta),
            Self::Fog => quality.fog = cycle_tier(quality.fog, delta),
            Self::Clouds => quality.clouds = cycle_tier(quality.clouds, delta),
            Self::Weather => quality.weather = cycle_tier(quality.weather, delta),
            Self::Water => quality.water = cycle_tier(quality.water, delta),
            Self::LightningFlashes => {
                s.graphics.lightning_flashes =
                    cycle(&FlashLevel::ALL, s.graphics.lightning_flashes, delta);
            }
            _ => {}
        }
    }
}

/// The next value in `list`, wrapping around.
fn cycle<T: Copy + PartialEq>(list: &[T], current: T, delta: i32) -> T {
    let index = list.iter().position(|&v| v == current).unwrap_or(0) as i32;
    list[(index + delta).rem_euclid(list.len() as i32) as usize]
}

fn cycle_tier(tier: GraphicsQuality, delta: i32) -> GraphicsQuality {
    cycle(&GraphicsQuality::ALL, tier, delta)
}

/// Presets wrap from Ultra to Low; a custom mix sits after Ultra.
fn step_preset(levels: QualityLevels, delta: i32) -> QualityLevels {
    let tier = match levels.preset() {
        Some(tier) => cycle_tier(tier, delta),
        None if delta > 0 => GraphicsQuality::Low,
        None => GraphicsQuality::Ultra,
    };
    QualityLevels::uniform(tier)
}

/// Steps a number on its grid, clamped to its range.
fn step_number(value: f32, delta: i32, (min, max, step): (f32, f32, f32)) -> f32 {
    let index = ((value - min) / step).round() + delta as f32;
    (min + index * step).clamp(min, max)
}

/// The next offered resolution; from one not on the list, the nearest.
fn step_resolution(list: &[UVec2], current: UVec2, delta: i32) -> UVec2 {
    if list.is_empty() {
        return current;
    }
    let area = |size: UVec2| size.x as i64 * size.y as i64;
    match list.iter().position(|&size| size == current) {
        Some(index) => list[(index as i32 + delta).clamp(0, list.len() as i32 - 1) as usize],
        None => *list
            .iter()
            .min_by_key(|&&size| (area(size) - area(current)).abs())
            .unwrap_or(&current),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_step_on_their_grid() {
        assert_eq!(step_number(75.0, 1, FOV), 80.0);
        assert_eq!(step_number(110.0, 1, FOV), 110.0);
        assert_eq!(step_number(1.0, 1, RENDER_SCALE), 1.0);
        assert!((step_number(1.0, -1, RENDER_SCALE) - 0.95).abs() < 1e-6);
        assert!((step_number(0.0, -3, BRIGHTNESS) + 0.3).abs() < 1e-6);
    }

    #[test]
    fn presets_and_custom() {
        let custom = QualityLevels {
            grass: GraphicsQuality::Low,
            ..default()
        };
        assert_eq!(step_preset(custom, 1).preset(), Some(GraphicsQuality::Low));
        assert_eq!(
            step_preset(QualityLevels::uniform(GraphicsQuality::Ultra), 1).preset(),
            Some(GraphicsQuality::Low)
        );
    }

    #[test]
    fn resolutions_clamp_and_snap() {
        let list = FALLBACK_RESOLUTIONS;
        assert_eq!(step_resolution(&list, list[0], -1), list[0]);
        assert_eq!(step_resolution(&list, list[1], 1), list[2]);
        // 1700 x 950 is nearest 1600 x 900.
        assert_eq!(step_resolution(&list, UVec2::new(1700, 950), 1), list[1]);
    }

    #[test]
    fn every_option_changes_and_comes_back() {
        let list = FALLBACK_RESOLUTIONS;
        for choice in [
            Choice::DisplayMode,
            Choice::Vsync,
            Choice::Fov,
            Choice::Textures,
            Choice::Taa,
            Choice::RenderScale,
            Choice::Brightness,
            Choice::MasterVolume,
            Choice::WeatherVolume,
            Choice::Sensitivity,
            Choice::InvertY,
        ] {
            let mut s = Settings::default();
            // Step down where the default sits at the top of its range.
            let delta = if matches!(choice, Choice::RenderScale | Choice::WeatherVolume) {
                -1
            } else {
                1
            };
            choice.step(&mut s, delta, &list);
            assert_ne!(s, Settings::default(), "{choice:?}");
            if choice != Choice::DisplayMode {
                choice.step(&mut s, -delta, &list);
                assert_eq!(s, Settings::default(), "{choice:?}");
            }
        }
    }

    #[test]
    fn checks_sliders_and_lists() {
        let list = FALLBACK_RESOLUTIONS;
        let mut s = Settings::default();
        assert!(!Choice::InvertY.checked(&s));
        Choice::InvertY.toggle(&mut s);
        assert!(s.controls.invert_y && Choice::InvertY.checked(&s));
        assert!(!Choice::LeanToggle.checked(&s));
        Choice::LeanToggle.toggle(&mut s);
        assert!(s.controls.lean_toggle);
        assert!(!Choice::AimToggle.checked(&s));
        Choice::AimToggle.toggle(&mut s);
        assert!(s.controls.aim_toggle);
        // The crosshair steps through its styles and round to off.
        assert_eq!(Choice::Crosshair.value(&s), "Dot");
        Choice::Crosshair.step(&mut s, 1, &list);
        assert_eq!(Choice::Crosshair.value(&s), "Cross");
        Choice::Crosshair.step(&mut s, 1, &list);
        assert_eq!(Choice::Crosshair.value(&s), "Dot and cross");
        Choice::Crosshair.step(&mut s, 1, &list);
        assert_eq!(s.interface.aim_mark, Crosshair::Off);
        // A dragged slider lands on its grid and stays in its range.
        Choice::HudScale.set_number(&mut s, 1.07);
        assert!((s.interface.hud_scale - 1.05).abs() < 1e-6);
        Choice::HudScale.set_number(&mut s, 9.0);
        assert!((s.interface.hud_scale - 1.3).abs() < 1e-6);
        assert_eq!(Choice::HudScale.value(&s), "130%");
        Choice::Brightness.set_number(&mut s, -0.04);
        assert_eq!(Choice::Brightness.value(&s), "0.0 EV");
        Choice::Brightness.set_number(&mut s, 0.3);
        assert_eq!(Choice::Brightness.value(&s), "+0.3 EV");
        Choice::Resolution.choose(&mut s, 2, &list);
        assert_eq!(s.video.resolution, list[2]);
        assert_eq!(Choice::Resolution.chosen(&s, &list), Some(2));
        assert_eq!(Choice::Resolution.value(&s), "1920 \u{d7} 1080");
        // A resolution the monitor does not offer is none of the list's.
        s.video.resolution = UVec2::new(1700, 950);
        assert_eq!(Choice::Resolution.chosen(&s, &list), None);
        // The weapon group goes Contextual, Off, Always.
        assert_eq!(Choice::HudWeapon.value(&s), "Contextual");
        Choice::HudWeapon.step(&mut s, 1, &list);
        assert_eq!(s.interface.weapon, HudVisibility::Off);
        // The U1 options, in the guide's order of choices.
        assert_eq!(Choice::InteractionPlacement.value(&s), "Below");
        Choice::InteractionPlacement.step(&mut s, 1, &list);
        assert_eq!(Choice::InteractionPlacement.value(&s), "Above");
        Choice::InteractionPlacement.step(&mut s, 1, &list);
        assert_eq!(
            s.interface.interaction_placement,
            InteractionPlacement::Offset
        );
        assert_eq!(Choice::VehicleCondition.value(&s), "Contextual");
        Choice::VehicleCondition.step(&mut s, 1, &list);
        assert_eq!(Choice::VehicleCondition.value(&s), "Full");
        Choice::VehicleCondition.step(&mut s, 1, &list);
        assert_eq!(s.interface.vehicle_condition, VehicleCondition::Off);
        assert_eq!(Choice::AmmoReadout.value(&s), "Exact");
        Choice::AmmoReadout.step(&mut s, 1, &list);
        assert_eq!(s.interface.ammo_readout, AmmoReadout::Checked);
        Choice::AmmoReadout.step(&mut s, 1, &list);
        assert_eq!(Choice::AmmoReadout.value(&s), "Exact");
        assert!(!Choice::ShifterWithHudOff.checked(&s));
        Choice::ShifterWithHudOff.toggle(&mut s);
        assert!(s.interface.shifter_with_hud_off);
        // In borderless the resolution cannot be changed, and says why.
        s.video.display_mode = DisplayMode::Borderless;
        assert!(!Choice::Resolution.enabled(&s));
        assert!(Choice::Resolution.help(&s).contains("desktop"));
    }

    #[test]
    fn every_option_has_its_control() {
        for choice in [Choice::Vsync, Choice::ShowHud, Choice::Taa] {
            assert_eq!(choice.control(), Control::Check, "{choice:?}");
        }
        for choice in [Choice::Fov, Choice::MasterVolume, Choice::HudOpacity] {
            assert!(
                matches!(choice.control(), Control::Slider { .. }),
                "{choice:?}"
            );
        }
        assert_eq!(Choice::Resolution.control(), Control::List);
        assert_eq!(Choice::Preset.control(), Control::Stepper);
        // A single override makes the preset Custom.
        let mut s = Settings::default();
        Choice::Grass.step(&mut s, 1, &[]);
        assert_eq!(Choice::Preset.value(&s), "Custom");
    }
}
