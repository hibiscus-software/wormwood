/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Which HUD groups show, and how strongly
//! (`docs/ui/WORMWOOD_UI_V3.md`, "Visibility and input").
//!
//! The rules, in order: nothing shows while the world loads, the game is
//! paused or Show HUD is off; a group set to Off or without data does not
//! show; a group set to Always shows; a Contextual group shows while its
//! trigger, its timer or a HUD check is active, and fades out when that
//! ends. A check never shows a group that is Off.
//!
//! The rules are [`Reveal`], which knows nothing of the engine; the
//! system [`decide`] feeds it and publishes [`HudShown`]. Everything the
//! HUD draws carries an [`Ink`], and one system ([`paint`]) gives it its
//! group's strength.

use bevy::prelude::*;

use super::{
    aim::HudAim,
    body::HudBody,
    condition::HudCondition,
    drive::HudDrive,
    status::HudStatus,
    weapon::{HudWeapon, Weapon},
};
use crate::{
    app::{AppState, PauseState},
    core::{Crosshair, HudVisibility, InterfaceSettings, Settings, VehicleCondition},
    input::Actions,
    ui::theme::{color, metric},
};

/// A check let go sooner than this was a tap, seconds.
const TAP: f32 = 0.3;
/// A tapped check stays this long after the key is let go.
const TAP_HOLD: f32 = 3.0;
/// The weather and clock stay this long after the weather changed.
const WEATHER_HOLD: f32 = 5.0;
/// The compass stays this long after navigating.
const COMPASS_HOLD: f32 = 2.5;
/// The weapon stays this long after its last event.
const WEAPON_HOLD: f32 = 3.0;
/// A group whose reason ended fades out over this long.
const FADE_OUT: f32 = 0.175;

/// The groups of the HUD that are shown and hidden on their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HudGroup {
    Status,
    Compass,
    Minimap,
    Weapon,
    /// An offer at the aim point, or the action selector.
    Prompt,
    Crosshair,
    /// Work in progress at the aim point, a refusal or a result.
    Use,
    /// The stamina bar.
    Stamina,
    /// The shifter overlay and the driving readout.
    Drive,
    /// The condition of a vehicle being inspected.
    Condition,
}

const GROUPS: usize = 10;

/// How strongly each group shows now, 0 to 1 (the HUD's opacity
/// included), and what else the groups need to know.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
pub struct HudShown {
    strength: [f32; GROUPS],
    /// The compass shows its bearing in figures.
    pub exact_bearing: bool,
    /// A HUD check is showing: the vehicle condition panel says it all.
    pub checking: bool,
}

impl HudShown {
    pub fn of(&self, group: HudGroup) -> f32 {
        self.strength[group as usize]
    }
}

/// What happened this frame that the rules care about.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Happened {
    /// The check key is down.
    pub check: bool,
    pub weather_changed: bool,
    /// The player is finding the way (the map key is down).
    pub navigating: bool,
    /// The weapon in hand, if any: drawn, fired, reloaded or its selector
    /// moved this frame, and whether its magazine is empty.
    pub weapon: Option<(bool, bool)>,
    /// An offer or the selector owns the space at the aim point.
    pub offer: bool,
    /// The look rests on something that can be used now.
    pub target: bool,
    /// Work, a refusal or a result owns the space at the aim point.
    pub said: bool,
    /// Stamina is not full.
    pub tired: bool,
    /// The readout of a vehicle being driven has something to show.
    pub readout: bool,
    /// The shifter is held.
    pub shifter: bool,
    /// A vehicle is being inspected.
    pub inspecting: bool,
}

/// The state of the rules between frames.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reveal {
    /// The check key was down last frame, and for how long.
    held: Option<f32>,
    /// A check that was cut short (pause, loading) waits for the key to be
    /// let go.
    spent: bool,
    /// Seconds a tapped check still shows.
    tapped: f32,
    weather: f32,
    compass: f32,
    weapon: f32,
    /// The contextual groups' strengths, which fade.
    fading: [f32; 4],
    /// The stamina bar's, which fades once stamina is full again.
    stamina: f32,
}

impl Reveal {
    /// Forgets the check and the timers: the HUD went away as a whole.
    fn clear(&mut self) {
        *self = Self {
            spent: true,
            ..default()
        };
    }

    /// Advances by `dt` seconds. `on` is false while the world loads or
    /// the game is paused. Returns each group's strength without the
    /// HUD's opacity, and whether a check is showing.
    pub fn step(
        &mut self,
        dt: f32,
        on: bool,
        now: Happened,
        settings: &InterfaceSettings,
    ) -> ([f32; GROUPS], bool) {
        if !on {
            self.clear();
            return ([0.0; GROUPS], false);
        }
        // The check: held, or tapped a moment ago.
        if now.check && !self.spent {
            self.held = Some(self.held.map_or(0.0, |held| held + dt));
            self.tapped = 0.0;
        } else {
            if let Some(held) = self.held.take()
                && held < TAP
            {
                self.tapped = TAP_HOLD;
            } else {
                self.tapped = (self.tapped - dt).max(0.0);
            }
            self.spent &= now.check;
        }
        let checking = self.held.is_some() || self.tapped > 0.0;

        let tick = |timer: &mut f32, restart: bool, hold: f32| {
            *timer = if restart {
                hold
            } else {
                (*timer - dt).max(0.0)
            };
            *timer > 0.0
        };
        let weather = tick(&mut self.weather, now.weather_changed, WEATHER_HOLD);
        let compass = tick(&mut self.compass, now.navigating, COMPASS_HOLD);
        let (event, empty) = now.weapon.unwrap_or_default();
        let weapon = tick(&mut self.weapon, event, WEAPON_HOLD);

        // (the group's setting, it has data, its own reason to show)
        let groups = [
            (settings.status, true, weather),
            (settings.compass, true, compass),
            (settings.minimap, true, now.navigating),
            (settings.weapon, now.weapon.is_some(), weapon || empty),
        ];
        let mut strength = [0.0; GROUPS];
        for (index, (mode, valid, reason)) in groups.into_iter().enumerate() {
            let fading = &mut self.fading[index];
            *fading = match mode {
                _ if !(settings.show_hud && valid) => 0.0,
                HudVisibility::Off => 0.0,
                HudVisibility::Always => 1.0,
                HudVisibility::Contextual if reason || checking => 1.0,
                HudVisibility::Contextual => (*fading - dt / FADE_OUT).max(0.0),
            };
            strength[index] = *fading;
        }
        let flag = |shown: bool| f32::from(u8::from(settings.show_hud && shown));
        strength[HudGroup::Prompt as usize] = flag(settings.interaction_prompts && now.offer);
        // The mark is there only while there is something to use, with
        // prompts on or off; what is said of work never draws it.
        strength[HudGroup::Crosshair as usize] =
            flag(settings.aim_mark != Crosshair::Off && now.target);
        // Work and what came of it are said with prompts off too.
        strength[HudGroup::Use as usize] = flag(now.said);
        strength[HudGroup::Condition as usize] =
            flag(settings.vehicle_condition != VehicleCondition::Off && now.inspecting);
        self.stamina = if !settings.show_hud {
            0.0
        } else if now.tired {
            1.0
        } else {
            (self.stamina - dt / FADE_OUT).max(0.0)
        };
        strength[HudGroup::Stamina as usize] = self.stamina;
        // With the HUD switched off nothing shows, but for the shifter
        // while it is held, and that only if the setting lets it.
        strength[HudGroup::Drive as usize] = f32::from(u8::from(
            (settings.show_hud && (now.readout || now.shifter))
                || (settings.shifter_with_hud_off && now.shifter),
        ));
        (strength, checking && settings.show_hud)
    }
}

/// What the HUD draws with: its group and its colour at full strength.
/// Text takes `color` (and a shadow of the same strength), an image is
/// tinted with it, anything else is filled with it and edged with `edge`.
/// To change a colour, change it here; [`paint`] does the rest.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Ink {
    pub group: HudGroup,
    pub color: Color,
    pub edge: Color,
}

impl Ink {
    pub fn new(group: HudGroup, color: Color) -> Self {
        Self {
            group,
            color,
            edge: Color::NONE,
        }
    }

    /// A line around nothing.
    pub fn edge(group: HudGroup, edge: Color) -> Self {
        Self {
            group,
            color: Color::NONE,
            edge,
        }
    }

    pub fn panel(group: HudGroup, fill: Color, edge: Color) -> Self {
        Self {
            group,
            color: fill,
            edge,
        }
    }
}

/// The dark shadow under HUD text and marks of `strength`.
pub fn shadow(strength: f32) -> Color {
    color::VOID.with_alpha(metric::HUD_SHADOW_ALPHA * strength)
}

/// `color` at `strength`.
pub fn faded(color: Color, strength: f32) -> Color {
    color.with_alpha(color.alpha() * strength)
}

/// Text of the HUD: shadowed, in its group's ink.
pub fn hud_text(
    group: HudGroup,
    text: impl Into<String>,
    font: TextFont,
    color: Color,
) -> impl Bundle {
    (
        Text::new(text),
        font,
        TextColor(color),
        TextShadow {
            offset: Vec2::splat(metric::HUD_SHADOW_OFFSET),
            color: shadow(color.alpha()),
        },
        Ink::new(group, color),
    )
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<HudShown>();
}

/// The states the game may be in (absent in a headless test).
type GameStates<'w> = (
    Option<Res<'w, State<AppState>>>,
    Option<Res<'w, State<PauseState>>>,
);

/// What [`decide`] keeps between frames: the rules' state, and what the
/// HUD showed last, to tell what changed.
#[derive(Default)]
pub(super) struct Memory {
    reveal: Reveal,
    last: Option<(HudStatus, Option<Weapon>)>,
}

/// Feeds the rules and publishes the result.
pub(super) fn decide(
    time: Res<Time<Real>>,
    (settings, actions): (Res<Settings>, Res<Actions>),
    (app, pause): GameStates,
    (status, weapon, body): (Res<HudStatus>, Res<HudWeapon>, Res<HudBody>),
    (aim, drive, condition): (Res<HudAim>, Res<HudDrive>, Res<HudCondition>),
    mut shown: ResMut<HudShown>,
    mut memory: Local<Memory>,
) {
    let Memory { reveal, last } = &mut *memory;
    let on = app.is_none_or(|state| *state.get() == AppState::InGame)
        && pause.is_none_or(|state| *state.get() == PauseState::Running);
    let (weather_changed, weapon_event) = match &*last {
        Some((before, held)) => (
            before.weather != status.weather,
            // Anything that changed about the weapon in hand is an event;
            // putting it away is not.
            weapon.0.is_some() && *held != weapon.0,
        ),
        // The first frame is not news.
        None => (false, weapon.0.is_some()),
    };
    if on {
        *last = Some((*status, weapon.0.clone()));
    }
    let now = Happened {
        check: actions.check_hud,
        weather_changed,
        navigating: actions.map_held,
        weapon: weapon
            .0
            .as_ref()
            .map(|weapon| (weapon_event, weapon.rounds == 0)),
        offer: aim.offers(),
        target: aim.target,
        said: aim.says(),
        tired: body.stamina.is_some_and(|stamina| stamina.share < 1.0),
        readout: drive.strip.is_some(),
        shifter: drive.shifter.is_some(),
        inspecting: condition.0.is_some(),
    };
    let interface = &settings.interface;
    let (mut strength, checking) = reveal.step(time.delta_secs(), on, now, interface);
    for strength in &mut strength {
        *strength *= interface.hud_opacity.clamp(0.0, 1.0);
    }
    shown.set_if_neq(HudShown {
        strength,
        exact_bearing: on && interface.show_hud && (interface.exact_bearing || checking),
        checking,
    });
}

type Painted<'a> = (
    &'a Ink,
    Option<&'a mut TextColor>,
    Option<&'a mut TextShadow>,
    Option<&'a mut ImageNode>,
    &'a mut BackgroundColor,
    &'a mut BorderColor,
);

/// Gives everything the HUD draws its colour at its group's strength.
pub(super) fn paint(shown: Res<HudShown>, mut inked: Query<Painted>) {
    for (ink, text, text_shadow, image, mut fill, mut border) in &mut inked {
        let strength = shown.of(ink.group);
        let tint = faded(ink.color, strength);
        if let Some(mut text) = text {
            text.set_if_neq(TextColor(tint));
            if let Some(mut text_shadow) = text_shadow {
                let dark = shadow(tint.alpha());
                if text_shadow.color != dark {
                    text_shadow.color = dark;
                }
            }
        } else if let Some(mut image) = image {
            if image.color != tint {
                image.color = tint;
            }
        } else {
            fill.set_if_neq(BackgroundColor(tint));
            let line = BorderColor::all(faded(ink.edge, strength));
            if *border != line {
                *border = line;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn run(
        reveal: &mut Reveal,
        seconds: f32,
        now: Happened,
        settings: &InterfaceSettings,
    ) -> ([f32; GROUPS], bool) {
        let mut out = ([0.0; GROUPS], false);
        for _ in 0..(seconds / DT).round() as usize {
            out = reveal.step(DT, true, now, settings);
        }
        out
    }

    fn contextual() -> InterfaceSettings {
        InterfaceSettings {
            status: HudVisibility::Contextual,
            compass: HudVisibility::Contextual,
            minimap: HudVisibility::Contextual,
            weapon: HudVisibility::Contextual,
            ..default()
        }
    }

    const CHECK: Happened = Happened {
        check: true,
        weather_changed: false,
        navigating: false,
        weapon: None,
        offer: false,
        target: false,
        said: false,
        tired: false,
        readout: false,
        shifter: false,
        inspecting: false,
    };
    const IDLE: Happened = Happened {
        check: false,
        ..CHECK
    };

    #[test]
    fn defaults_show_all_but_the_weapon() {
        let settings = InterfaceSettings::default();
        let mut reveal = Reveal::default();
        let armed = Happened {
            weapon: Some((false, false)),
            ..IDLE
        };
        let (shown, checking) = run(&mut reveal, 1.0, armed, &settings);
        assert_eq!(shown[..4], [1.0, 1.0, 1.0, 0.0]);
        assert!(!checking);
        // Unarmed there is no panel, whatever is asked.
        let (shown, _) = run(&mut reveal, 0.1, CHECK, &settings);
        assert_eq!(shown[HudGroup::Weapon as usize], 0.0);
    }

    #[test]
    fn a_tap_holds_three_seconds_and_a_hold_ends_on_release() {
        let settings = contextual();
        let mut reveal = Reveal::default();
        run(&mut reveal, 0.1, CHECK, &settings);
        let (shown, checking) = run(&mut reveal, 2.9, IDLE, &settings);
        assert!(checking);
        assert_eq!(shown[HudGroup::Compass as usize], 1.0);
        let (shown, checking) = run(&mut reveal, 0.5, IDLE, &settings);
        assert!(!checking);
        assert_eq!(shown[HudGroup::Compass as usize], 0.0);

        let (shown, checking) = run(&mut reveal, 1.0, CHECK, &settings);
        assert!(checking);
        assert_eq!(shown[HudGroup::Minimap as usize], 1.0);
        let (shown, checking) = run(&mut reveal, DT, IDLE, &settings);
        assert!(!checking);
        // It fades; it does not vanish.
        let left = shown[HudGroup::Minimap as usize];
        assert!(left > 0.0 && left < 1.0, "{left}");
        let (shown, _) = run(&mut reveal, 0.25, IDLE, &settings);
        assert_eq!(shown[HudGroup::Minimap as usize], 0.0);
    }

    #[test]
    fn a_check_never_shows_what_is_off() {
        let settings = InterfaceSettings {
            minimap: HudVisibility::Off,
            compass: HudVisibility::Contextual,
            ..default()
        };
        let mut reveal = Reveal::default();
        let (shown, checking) = run(&mut reveal, 0.1, CHECK, &settings);
        assert!(checking);
        assert_eq!(shown[HudGroup::Compass as usize], 1.0);
        assert_eq!(shown[HudGroup::Minimap as usize], 0.0);

        let hidden = InterfaceSettings {
            show_hud: false,
            aim_mark: Crosshair::Cross,
            ..settings
        };
        let (shown, checking) = run(&mut reveal, 0.1, CHECK, &hidden);
        assert_eq!(shown, [0.0; GROUPS]);
        assert!(!checking);
    }

    #[test]
    fn a_pause_clears_a_held_check() {
        let settings = contextual();
        let mut reveal = Reveal::default();
        run(&mut reveal, 0.1, CHECK, &settings);
        assert_eq!(
            reveal.step(DT, false, IDLE, &settings),
            ([0.0; GROUPS], false)
        );
        // Back in the game with the key let go: nothing, not a tap's hold.
        let (shown, checking) = run(&mut reveal, 0.1, IDLE, &settings);
        assert!(!checking);
        assert_eq!(shown[..4], [0.0; 4]);
        // A key still down from before waits to be let go.
        reveal.step(DT, false, CHECK, &settings);
        assert!(!run(&mut reveal, 0.1, CHECK, &settings).1);
        run(&mut reveal, 0.1, IDLE, &settings);
        assert!(run(&mut reveal, 0.5, CHECK, &settings).1);
    }

    #[test]
    fn timers_follow_their_events() {
        let settings = contextual();
        let mut reveal = Reveal::default();
        let news = Happened {
            weather_changed: true,
            navigating: true,
            weapon: Some((true, false)),
            ..IDLE
        };
        reveal.step(DT, true, news, &settings);
        let armed = Happened {
            weapon: Some((false, false)),
            ..IDLE
        };
        let (shown, _) = run(&mut reveal, 2.0, armed, &settings);
        // The map goes when the key does; the rest hold.
        assert_eq!(shown[..4], [1.0, 1.0, 0.0, 1.0]);
        let (shown, _) = run(&mut reveal, 1.5, armed, &settings);
        assert_eq!(shown[..4], [1.0, 0.0, 0.0, 0.0]);
        let (shown, _) = run(&mut reveal, 2.0, armed, &settings);
        assert_eq!(shown[..4], [0.0; 4]);

        // An empty magazine stays in view, unless the group is off.
        let empty = Happened {
            weapon: Some((false, true)),
            ..IDLE
        };
        let (shown, _) = run(&mut reveal, 10.0, empty, &settings);
        assert_eq!(shown[HudGroup::Weapon as usize], 1.0);
        let off = InterfaceSettings {
            weapon: HudVisibility::Off,
            ..settings
        };
        let (shown, _) = run(&mut reveal, 0.1, empty, &off);
        assert_eq!(shown[HudGroup::Weapon as usize], 0.0);
    }

    #[test]
    fn the_stamina_bar_shows_while_tired_and_fades() {
        let mut settings = InterfaceSettings::default();
        let mut reveal = Reveal::default();
        let bar = HudGroup::Stamina as usize;
        let (shown, _) = run(&mut reveal, 0.5, IDLE, &settings);
        assert_eq!(shown[bar], 0.0);
        let tired = Happened {
            tired: true,
            ..IDLE
        };
        let (shown, _) = run(&mut reveal, 0.1, tired, &settings);
        assert_eq!(shown[bar], 1.0);
        let (shown, _) = run(&mut reveal, FADE_OUT / 2.0, IDLE, &settings);
        assert!(
            shown[bar] > 0.0 && shown[bar] < 1.0,
            "fading: {}",
            shown[bar]
        );
        let (shown, _) = run(&mut reveal, FADE_OUT, IDLE, &settings);
        assert_eq!(shown[bar], 0.0);
        // It obeys Show HUD.
        settings.show_hud = false;
        let (shown, _) = run(&mut reveal, 0.1, tired, &settings);
        assert_eq!(shown[bar], 0.0);
    }

    #[test]
    fn prompts_and_the_crosshair_follow_their_boxes() {
        let mut settings = InterfaceSettings::default();
        let mut reveal = Reveal::default();
        let target = Happened {
            offer: true,
            target: true,
            ..IDLE
        };
        let (shown, _) = run(&mut reveal, 0.1, target, &settings);
        assert_eq!(shown[HudGroup::Prompt as usize], 1.0);
        assert_eq!(shown[HudGroup::Crosshair as usize], 1.0);
        // A lost target clears both at once: the mark is there only
        // while there is something to use.
        let (shown, _) = reveal.step(DT, true, IDLE, &settings);
        assert_eq!(shown[HudGroup::Prompt as usize], 0.0);
        assert_eq!(shown[HudGroup::Crosshair as usize], 0.0);
        settings.interaction_prompts = false;
        settings.aim_mark = Crosshair::DotCross;
        let (shown, _) = run(&mut reveal, 0.1, target, &settings);
        assert_eq!(shown[HudGroup::Prompt as usize], 0.0);
        assert_eq!(shown[HudGroup::Crosshair as usize], 1.0);
        settings.aim_mark = Crosshair::Off;
        let (shown, _) = run(&mut reveal, 0.1, target, &settings);
        assert_eq!(shown[HudGroup::Crosshair as usize], 0.0);
    }

    /// The mark is drawn from a live target only: work under way, a
    /// refusal or a result at the aim point never draws it, and each is
    /// said whether prompts are on or off.
    #[test]
    fn what_is_said_never_draws_the_mark() {
        let mut settings = InterfaceSettings::default();
        let mut reveal = Reveal::default();
        let said = Happened { said: true, ..IDLE };
        for prompts in [true, false] {
            settings.interaction_prompts = prompts;
            let (shown, _) = run(&mut reveal, 0.1, said, &settings);
            assert_eq!(shown[HudGroup::Use as usize], 1.0);
            assert_eq!(shown[HudGroup::Crosshair as usize], 0.0);
            assert_eq!(shown[HudGroup::Prompt as usize], 0.0);
        }
        // It goes with the HUD.
        settings.show_hud = false;
        let (shown, _) = run(&mut reveal, 0.1, said, &settings);
        assert_eq!(shown[HudGroup::Use as usize], 0.0);
    }

    /// The condition panel shows while a vehicle is inspected, unless it
    /// is off; a check never brings it back, nor does it show with the
    /// HUD off.
    #[test]
    fn the_condition_panel_follows_its_setting() {
        let mut settings = InterfaceSettings::default();
        let mut reveal = Reveal::default();
        let panel = HudGroup::Condition as usize;
        let hood = Happened {
            inspecting: true,
            ..IDLE
        };
        let checked = Happened {
            check: true,
            ..hood
        };
        assert_eq!(run(&mut reveal, 0.1, hood, &settings).0[panel], 1.0);
        assert_eq!(run(&mut reveal, 0.1, IDLE, &settings).0[panel], 0.0);
        let (shown, checking) = run(&mut reveal, 0.1, checked, &settings);
        assert!(checking);
        assert_eq!(shown[panel], 1.0);
        settings.vehicle_condition = VehicleCondition::Full;
        assert_eq!(run(&mut reveal, 0.1, hood, &settings).0[panel], 1.0);
        settings.vehicle_condition = VehicleCondition::Off;
        assert_eq!(run(&mut reveal, 0.1, hood, &settings).0[panel], 0.0);
        assert_eq!(run(&mut reveal, 0.1, checked, &settings).0[panel], 0.0);
        settings.vehicle_condition = VehicleCondition::Contextual;
        settings.show_hud = false;
        assert_eq!(run(&mut reveal, 0.1, checked, &settings).0[panel], 0.0);
    }

    /// Show HUD off hides the readout and the shifter; the setting lets
    /// the held shifter through and nothing else.
    #[test]
    fn the_shifter_obeys_show_hud_unless_let_through() {
        let mut settings = InterfaceSettings::default();
        let mut reveal = Reveal::default();
        let drive = HudGroup::Drive as usize;
        let readout = Happened {
            readout: true,
            ..IDLE
        };
        let held = Happened {
            shifter: true,
            ..IDLE
        };
        assert_eq!(run(&mut reveal, 0.1, readout, &settings).0[drive], 1.0);
        assert_eq!(run(&mut reveal, 0.1, held, &settings).0[drive], 1.0);
        settings.show_hud = false;
        assert_eq!(run(&mut reveal, 0.1, readout, &settings).0[drive], 0.0);
        assert_eq!(run(&mut reveal, 0.1, held, &settings).0[drive], 0.0);
        settings.shifter_with_hud_off = true;
        assert_eq!(run(&mut reveal, 0.1, readout, &settings).0[drive], 0.0);
        let (shown, _) = run(&mut reveal, 0.1, held, &settings);
        assert_eq!(shown[drive], 1.0);
        // Only the shifter: every other group stays dark.
        assert_eq!(shown.iter().filter(|strength| **strength > 0.0).count(), 1);
        // A menu is never bypassed.
        assert_eq!(
            reveal.step(DT, false, held, &settings),
            ([0.0; GROUPS], false)
        );
    }
}
