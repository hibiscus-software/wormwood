/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Settings: a centred panel with five tabs (Video, Graphics, Audio,
//! Controls, Interface), two columns of options, one line of help and a
//! footer that stays where it is (`docs/ui/WORMWOOD_UI_V3.md`,
//! "Settings").
//!
//! Controls has five pages inside it: General (the keys on foot), Mouse
//! and lean, Weapons (the keys of a weapon), Driving (the keys of the
//! driving seat) and Assists (what the game does for the driver), chosen
//! by a row of smaller tabs at the top of the page; Q and E still go from
//! tab to tab. Each page resets on its own.
//!
//! Edits are staged in [`PendingSettings`]; nothing changes until Apply.
//!
//! - **Apply** copies them into [`Settings`] (the game follows from there)
//!   and writes the settings file. A new display mode is on trial for 15
//!   seconds: kept only if confirmed, otherwise the old one comes back,
//!   and only a confirmed mode is written.
//! - **Revert** puts the staged settings back to the applied ones, on every
//!   page. **Reset tab** stages the defaults of the page that is showing.
//! - **Back** (and Esc) returns to the pause list, asking first if there
//!   are staged changes.
//!
//! Only options that ship are here; development tuning stays in
//! `settings.ron`.

mod keys;
mod options;

use bevy::{
    input::InputSystems,
    picking::hover::Hovered,
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button, Slider, SliderValue, ValueChange, observe},
};

use super::{
    dialog::{Dialog, DialogAnswer, ListOpen, OpenDialog, VIDEO_TRIAL_S},
    pause::{PauseScreen, refocus},
};
use crate::{
    core::{
        AudioSettings, ControlSettings, DisplayMode, GraphicsSettings, InterfaceSettings, Settings,
        VideoSettings,
    },
    ui::{
        theme::{UiAssets, color, metric},
        widgets::{
            MenuSystems,
            controls::{
                CONTROL_HEIGHT, CONTROL_WIDTH, button, caption, checkbox, field, keycap,
                option_row, slider, stepper,
            },
            focus::{Adjust, FocusFirst, Focusable, MenuFocus, MenuInput, MenuKeysHeld, layer},
            look::{Look, Part, Primary, Selected},
        },
    },
};
pub(crate) use keys::key_name;
use keys::{BindAction, MouseBound, Rebinding, bind_name};
use options::{Choice, Control, Resolutions};

const PANEL_WIDTH: f32 = 900.0;
const PANEL_HEIGHT: f32 = 535.0;
/// The Interface tab has a row more than the others hold (handoff U1).
const PANEL_HEIGHT_INTERFACE: f32 = 556.0;
const HEADER_HEIGHT: f32 = 58.0;
const FOOTER_HEIGHT: f32 = 64.0;
/// Space between the panel's edge and its content.
const SIDE: f32 = 24.0;
/// Space between the two columns of a page.
const GUTTER: f32 = 38.0;
const TITLE_WIDTH: f32 = 137.0;
const TAB_WIDTH: f32 = 110.0;
const UNDERLINE: f32 = 2.0;
/// A tab of the pages inside a tab.
const PAGE_TAB: Vec2 = Vec2::new(96.0, 28.0);
const FOOTER_BUTTON: f32 = 100.0;
/// Height of a line of an open list.
const ITEM_HEIGHT: f32 = 26.0;
/// Where the footer's controls come in the order of the focus.
const FOOTER_ORDER: i32 = 1000;

#[derive(Component, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    #[default]
    Video,
    Graphics,
    Audio,
    Controls,
    /// How the mouse, the lean keys and the aim button answer.
    MouseLean,
    /// The keys of a weapon (handoff W3).
    Weapons,
    Driving,
    /// What the game does for the driver.
    Assists,
    Interface,
}

impl SettingsTab {
    #[cfg(test)]
    pub const ALL: [Self; 9] = [
        Self::Video,
        Self::Graphics,
        Self::Audio,
        Self::Controls,
        Self::MouseLean,
        Self::Weapons,
        Self::Driving,
        Self::Assists,
        Self::Interface,
    ];

    /// The tabs of the bar. Mouse and lean, Weapons, Driving and Assists
    /// are pages inside Controls.
    pub const BAR: [Self; 5] = [
        Self::Video,
        Self::Graphics,
        Self::Audio,
        Self::Controls,
        Self::Interface,
    ];

    /// The tab of the bar this page is under.
    pub fn bar(self) -> Self {
        match self {
            Self::MouseLean | Self::Weapons | Self::Driving | Self::Assists => Self::Controls,
            other => other,
        }
    }

    /// The pages inside this page's tab, when it has more than one, each
    /// with its name there.
    fn pages(self) -> &'static [(Self, &'static str)] {
        match self.bar() {
            Self::Controls => &[
                (Self::Controls, "General"),
                (Self::MouseLean, "Mouse and lean"),
                (Self::Weapons, "Weapons"),
                (Self::Driving, "Driving"),
                (Self::Assists, "Assists"),
            ],
            _ => &[],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Video => "Video",
            Self::Graphics => "Graphics",
            Self::Audio => "Audio",
            Self::Controls => "Controls",
            Self::MouseLean => "Mouse and lean",
            Self::Weapons => "Weapons",
            Self::Driving => "Driving",
            Self::Assists => "Assists",
            Self::Interface => "Interface",
        }
    }

    /// The help line when no option has the focus.
    fn help(self) -> &'static str {
        match self {
            Self::Video => {
                "The display and the view. A new display mode is asked about before it is kept."
            }
            Self::Graphics => {
                "Quality and image. Lower the quality settings first if the game runs slowly."
            }
            Self::Audio => "Volumes. Master scales the others.",
            Self::Controls => "Choose a key, then press the new one. A key already in use swaps.",
            Self::Driving => {
                "The keys of the driving seat. They are their own set: W can be forward and throttle."
            }
            Self::MouseLean => "How the mouse, the lean keys and the aim button answer.",
            Self::Weapons => {
                "The keys of a weapon, on foot. Aim and Fire take a key or a mouse button."
            }
            Self::Assists => "What the game does for the driver.",
            Self::Interface => {
                "What the HUD shows and when. Contextual parts appear when they matter."
            }
        }
    }

    /// The page's two columns: a caption and its rows.
    fn columns(self) -> [(&'static str, Vec<Row>); 2] {
        use Choice as C;
        let options = |choices: &[Choice]| choices.iter().copied().map(Row::Option).collect();
        let keys = |actions: &[BindAction]| actions.iter().copied().map(Row::Key).collect();
        match self {
            Self::Video => [
                (
                    "Display",
                    options(&[C::DisplayMode, C::Resolution, C::Vsync]),
                ),
                ("View", options(&[C::Fov, C::HeadMotion])),
            ],
            Self::Graphics => [
                (
                    "Quality",
                    options(&[
                        C::Preset,
                        C::Textures,
                        C::Shadows,
                        C::Grass,
                        C::Fog,
                        C::Clouds,
                        C::Weather,
                        C::Water,
                    ]),
                ),
                (
                    "Image",
                    options(&[
                        C::Taa,
                        C::Bloom,
                        C::FilmGrain,
                        C::Vignette,
                        C::LightningFlashes,
                        C::RenderScale,
                        C::Brightness,
                    ]),
                ),
            ],
            Self::Audio => [
                (
                    "Volume",
                    options(&[
                        C::MasterVolume,
                        C::AmbienceVolume,
                        C::WeatherVolume,
                        C::EffectsVolume,
                    ]),
                ),
                ("", Vec::new()),
            ],
            Self::Controls => {
                // Fifteen keys fill the page: the mouse and the lean
                // toggle have a page of their own.
                let right: Vec<Row> = keys(&[
                    BindAction::Walk,
                    BindAction::LeanLeft,
                    BindAction::LeanRight,
                    BindAction::LeanSmooth,
                    BindAction::CheckHud,
                    BindAction::Interact,
                    BindAction::Inventory,
                ]);
                [
                    (
                        "Movement",
                        keys(&[
                            BindAction::Forward,
                            BindAction::Back,
                            BindAction::Left,
                            BindAction::Right,
                            BindAction::Sprint,
                            BindAction::Jump,
                            BindAction::Crouch,
                            BindAction::Prone,
                        ]),
                    ),
                    ("Lean and actions", right),
                ]
            }
            Self::Assists => [
                (
                    "Clutch, gears and steering",
                    options(&[
                        C::AutomaticClutch,
                        C::AutomaticGearbox,
                        C::ShifterSensitivity,
                        C::SteeringHelp,
                    ]),
                ),
                ("", Vec::new()),
            ],
            Self::MouseLean => [
                ("Mouse", options(&[C::Sensitivity, C::InvertY])),
                ("Lean and aim", options(&[C::LeanToggle, C::AimToggle])),
            ],
            Self::Weapons => [
                (
                    "Carry, aim and fire",
                    keys(&[
                        BindAction::WeaponSling,
                        BindAction::WeaponBack,
                        BindAction::Aim,
                        BindAction::Fire,
                        BindAction::FireMode,
                        BindAction::Reload,
                        BindAction::FastReload,
                    ]),
                ),
                ("Action, stock and view", {
                    let mut rows: Vec<Row> = keys(&[
                        BindAction::Charge,
                        BindAction::CheckMagazine,
                        BindAction::CheckChamber,
                        BindAction::FoldStock,
                        BindAction::StockLength,
                    ]);
                    rows.push(Row::Option(C::ViewKick));
                    rows
                }),
            ],
            Self::Driving => {
                let right: Vec<Row> = keys(&[
                    BindAction::Horn,
                    BindAction::Lights,
                    BindAction::Wipers,
                    BindAction::IndicatorLeft,
                    BindAction::IndicatorRight,
                    BindAction::FrontAxle,
                    BindAction::Range,
                ]);
                [
                    (
                        "Pedals, wheel and gears",
                        keys(&[
                            BindAction::Throttle,
                            BindAction::Brake,
                            BindAction::SteerLeft,
                            BindAction::SteerRight,
                            BindAction::Clutch,
                            BindAction::Handbrake,
                            BindAction::Shifter,
                            BindAction::Ignition,
                        ]),
                    ),
                    ("Switches and levers", right),
                ]
            }
            Self::Interface => [
                (
                    "Visibility",
                    options(&[
                        C::HudStatus,
                        C::HudCompass,
                        C::HudMinimap,
                        C::HudWeapon,
                        C::ShowHud,
                        C::VehicleCondition,
                        C::DrivingReadout,
                        C::ShifterWithHudOff,
                    ]),
                ),
                (
                    "Display",
                    options(&[
                        C::HudScale,
                        C::HudOpacity,
                        C::ExactBearing,
                        C::InteractionPrompts,
                        C::InteractionPlacement,
                        C::Crosshair,
                        C::HighContrastIcons,
                        // Not the guide's: it has no rows for these.
                        C::AmmoReadout,
                        C::DiscordPresence,
                    ]),
                ),
            ],
        }
    }

    fn reset(self, settings: &mut Settings) {
        match self {
            Self::Video => settings.video = VideoSettings::default(),
            Self::Graphics => settings.graphics = GraphicsSettings::default(),
            Self::Audio => settings.audio = AudioSettings::default(),
            // The walking keys. Every other page of Controls resets
            // what it shows and nothing else.
            Self::Controls => settings.controls.keys = ControlSettings::default().keys,
            Self::Driving => {
                settings.controls.vehicle_keys = ControlSettings::default().vehicle_keys;
            }
            Self::Assists => {
                let fresh = ControlSettings::default();
                settings.controls.automatic_clutch_always = fresh.automatic_clutch_always;
                settings.controls.automatic_gearbox = fresh.automatic_gearbox;
                settings.controls.steering_help = fresh.steering_help;
                settings.controls.shifter_sensitivity = fresh.shifter_sensitivity;
            }
            Self::MouseLean => {
                let fresh = ControlSettings::default();
                settings.controls.mouse_sensitivity = fresh.mouse_sensitivity;
                settings.controls.invert_y = fresh.invert_y;
                settings.controls.lean_toggle = fresh.lean_toggle;
                settings.controls.aim_toggle = fresh.aim_toggle;
            }
            Self::Weapons => {
                settings.controls.view_kick = ControlSettings::default().view_kick;
                settings.controls.weapon_keys = ControlSettings::default().weapon_keys;
            }
            Self::Interface => settings.interface = InterfaceSettings::default(),
        }
    }
}

/// A row of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Option(Choice),
    Key(BindAction),
}

/// The tab currently showing.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveSettingsTab(pub SettingsTab);

/// The settings as edited on the screen, not yet applied.
#[derive(Resource, Debug, Clone)]
pub struct PendingSettings(pub Settings);

#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    /// Leave for the pause list (asking first if changes are staged).
    Back,
    /// Stage the defaults of the showing tab.
    ResetTab,
    /// Put the staged settings back to the applied ones.
    Revert,
    /// Commit the staged settings.
    Apply,
}

/// Something the screen has to say in its help line: a key that swapped,
/// a file that could not be written.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct SettingsNotice {
    text: String,
    error: bool,
}

impl SettingsNotice {
    pub fn say(&mut self, text: String) {
        *self = Self { text, error: false };
    }

    fn fail(&mut self, text: String) {
        *self = Self { text, error: true };
    }

    pub fn clear(&mut self) {
        if !self.text.is_empty() {
            *self = Self::default();
        }
    }
}

/// The display mode that was in effect before the one on trial.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
struct VideoTrial(Option<(DisplayMode, UVec2)>);

/// The list that is open, and the row it belongs to.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
struct OpenList(Option<Choice>);

/// The part of the panel a tab fills.
#[derive(Component)]
struct PageBody;
#[derive(Component)]
struct HelpLine;
/// The text that shows an option's value.
#[derive(Component)]
struct ValueText;
/// The tick of an option's checkbox.
#[derive(Component)]
struct CheckMark;
/// The box of a list or of a key binding.
#[derive(Component)]
struct FieldBox;
/// Everything spawned for the open list.
#[derive(Component)]
struct ListPart;
/// The panel itself, whose height follows the tab.
#[derive(Component)]
struct Panel;

/// Footer buttons that only act when something is staged.
#[derive(Component)]
struct NeedsChanges;

pub struct SettingsMenuPlugin;

impl Plugin for SettingsMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveSettingsTab>()
            .init_resource::<Rebinding>()
            .init_resource::<MouseBound>()
            .init_resource::<Resolutions>()
            .init_resource::<SettingsNotice>()
            .init_resource::<VideoTrial>()
            .init_resource::<OpenList>()
            .add_message::<SettingsAction>()
            .add_systems(
                OnEnter(PauseScreen::Settings),
                (
                    open,
                    refocus,
                    options::list_resolutions,
                    spawn_settings_menu,
                )
                    .chain(),
            )
            .add_systems(OnExit(PauseScreen::Settings), close)
            .add_systems(
                PreUpdate,
                keys::capture_key
                    .after(InputSystems)
                    .in_set(super::MenuKeys)
                    .run_if(in_state(PauseScreen::Settings)),
            )
            .add_systems(
                Update,
                (
                    (
                        handle_actions,
                        handle_answers,
                        switch_tabs,
                        size_panel,
                        fill_page,
                        show_list,
                    )
                        .chain()
                        .in_set(MenuSystems::Act),
                    (
                        show_tabs,
                        show_values,
                        show_sliders,
                        show_bindings,
                        enable_controls,
                        show_help,
                    )
                        .after(MenuSystems::Act)
                        .before(MenuSystems::Draw),
                )
                    .run_if(in_state(PauseScreen::Settings)),
            )
            // A display mode on trial is answered even if the screen was
            // left meanwhile.
            .add_systems(Update, end_trial.after(MenuSystems::Input));
    }
}

fn open(
    mut commands: Commands,
    settings: Res<Settings>,
    mut active: ResMut<ActiveSettingsTab>,
    mut notice: ResMut<SettingsNotice>,
) {
    active.0 = SettingsTab::default();
    notice.clear();
    commands.insert_resource(PendingSettings(settings.clone()));
}

fn close(
    mut commands: Commands,
    mut rebinding: ResMut<Rebinding>,
    mut held: ResMut<MenuKeysHeld>,
    mut list: ResMut<OpenList>,
    mut list_open: ResMut<ListOpen>,
    parts: Query<Entity, With<ListPart>>,
) {
    rebinding.0 = None;
    held.0 = false;
    list.0 = None;
    list_open.0 = false;
    for part in &parts {
        commands.entity(part).despawn();
    }
    commands.remove_resource::<PendingSettings>();
}

/// True if two settings differ in the display mode a window is made with.
fn mode_differs(a: &VideoSettings, b: &VideoSettings) -> bool {
    a.display_mode != b.display_mode
        || (a.resolution != b.resolution && b.display_mode != DisplayMode::Borderless)
}

fn handle_actions(
    mut actions: MessageReader<SettingsAction>,
    (active, time): (Res<ActiveSettingsTab>, Res<Time<Real>>),
    (mut settings, mut pending): (ResMut<Settings>, ResMut<PendingSettings>),
    (mut rebinding, mut notice, mut trial): (
        ResMut<Rebinding>,
        ResMut<SettingsNotice>,
        ResMut<VideoTrial>,
    ),
    (mut dialog, mut list_open): (ResMut<OpenDialog>, ResMut<ListOpen>),
    mut next: ResMut<NextState<PauseScreen>>,
) {
    for action in actions.read() {
        rebinding.0 = None;
        list_open.0 = false;
        notice.clear();
        match action {
            SettingsAction::Apply => {
                if *settings == pending.0 {
                    continue;
                }
                let before = settings.video.clone();
                *settings = pending.0.clone();
                let saved = if mode_differs(&before, &settings.video) {
                    // The new mode is shown and asked about; until it is
                    // confirmed the file keeps the old one.
                    trial.0 = Some((before.display_mode, before.resolution));
                    dialog.0 = Some(Dialog::KeepVideo {
                        until: time.elapsed_secs_f64() + VIDEO_TRIAL_S,
                    });
                    let mut safe = settings.clone();
                    safe.video.display_mode = before.display_mode;
                    safe.video.resolution = before.resolution;
                    safe.save()
                } else {
                    settings.save()
                };
                if let Err(error) = saved {
                    notice.fail(error);
                }
            }
            SettingsAction::Revert => pending.0 = settings.clone(),
            SettingsAction::ResetTab => active.0.reset(&mut pending.0),
            SettingsAction::Back => {
                if *settings == pending.0 {
                    next.set(PauseScreen::Main);
                } else {
                    dialog.0 = Some(Dialog::Discard);
                }
            }
        }
    }
}

fn handle_answers(
    mut answers: MessageReader<DialogAnswer>,
    mut next: ResMut<NextState<PauseScreen>>,
) {
    for answer in answers.read() {
        if answer.dialog == Dialog::Discard && answer.confirmed {
            next.set(PauseScreen::Main);
        }
    }
}

/// Keeps or takes back a display mode on trial.
fn end_trial(
    mut answers: MessageReader<DialogAnswer>,
    mut trial: ResMut<VideoTrial>,
    mut settings: ResMut<Settings>,
    mut pending: Option<ResMut<PendingSettings>>,
    mut notice: ResMut<SettingsNotice>,
) {
    for answer in answers.read() {
        if !matches!(answer.dialog, Dialog::KeepVideo { .. }) {
            continue;
        }
        let Some((mode, resolution)) = trial.0.take() else {
            continue;
        };
        if answer.confirmed {
            if let Err(error) = settings.save() {
                notice.fail(error);
            }
            continue;
        }
        settings.video.display_mode = mode;
        settings.video.resolution = resolution;
        if let Some(pending) = pending.as_mut() {
            pending.0.video.display_mode = mode;
            pending.0.video.resolution = resolution;
        }
        notice.say("The previous display mode is back.".into());
    }
}

/// Q and E (a controller's shoulder buttons) go to the tab before and
/// after.
fn switch_tabs(input: Res<MenuInput>, mut active: ResMut<ActiveSettingsTab>) {
    if input.tab == 0 {
        return;
    }
    let all = SettingsTab::BAR;
    let at = all
        .iter()
        .position(|&tab| tab == active.0.bar())
        .unwrap_or(0) as i32;
    active.0 = all[(at + input.tab).rem_euclid(all.len() as i32) as usize];
}

fn tab_button(ui: &UiAssets, which: SettingsTab) -> impl Bundle + use<> {
    (
        Button,
        Hovered::default(),
        Look::Tab,
        which,
        Node {
            width: px(TAB_WIDTH),
            height: percent(100),
            border: UiRect::bottom(px(UNDERLINE)),
            padding: UiRect::top(px(UNDERLINE)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        children![(
            Part::Label,
            Text::new(which.label().to_uppercase()),
            ui.semibold(metric::TEXT_OPTION),
            TextColor(color::STEEL),
        )],
        observe(
            move |_: On<Activate>, mut active: ResMut<ActiveSettingsTab>| {
                active.set_if_neq(ActiveSettingsTab(which));
            },
        ),
    )
}

/// A page inside a tab: a smaller tab in a row at the top of the page.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct PageTab(SettingsTab);

fn page_button(ui: &UiAssets, which: SettingsTab, label: &str) -> impl Bundle + use<> {
    (
        Button,
        Hovered::default(),
        Look::Tab,
        PageTab(which),
        Node {
            width: px(PAGE_TAB.x),
            height: px(PAGE_TAB.y),
            border: UiRect::bottom(px(UNDERLINE)),
            padding: UiRect::top(px(UNDERLINE)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        children![(
            Part::Label,
            Text::new(label.to_uppercase()),
            ui.semibold(metric::TEXT_CAPTION),
            TextColor(color::STEEL),
        )],
        observe(
            move |_: On<Activate>, mut active: ResMut<ActiveSettingsTab>| {
                active.set_if_neq(ActiveSettingsTab(which));
            },
        ),
    )
}

fn footer_button(
    ui: &UiAssets,
    label: &str,
    width: f32,
    order: i32,
    action: SettingsAction,
) -> impl Bundle + use<> {
    (
        button(ui, label, width, layer::PAGE, FOOTER_ORDER + order),
        observe(
            move |_: On<Activate>, mut out: MessageWriter<SettingsAction>| {
                out.write(action);
            },
        ),
    )
}

fn spawn_settings_menu(mut commands: Commands, ui: Res<UiAssets>) {
    let ui = &*ui;
    let line = BorderColor::all(color::GUNMETAL_600);
    let mut tabs = commands.spawn(Node {
        height: percent(100),
        // The underline of the open tab lies on the header's own line.
        margin: UiRect::bottom(px(-metric::HAIRLINE)),
        ..default()
    });
    tabs.with_children(|tabs| {
        for which in SettingsTab::BAR {
            tabs.spawn(tab_button(ui, which));
        }
    });
    let tabs = tabs.id();
    let header = commands
        .spawn((
            Node {
                width: percent(100),
                height: px(HEADER_HEIGHT),
                border: UiRect::bottom(px(metric::HAIRLINE)),
                padding: UiRect::left(px(SIDE - metric::HAIRLINE)),
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..default()
            },
            line,
            children![(
                Node {
                    width: px(TITLE_WIDTH),
                    ..default()
                },
                Text::new("SETTINGS"),
                ui.semibold(metric::TEXT_HEADING),
                TextColor(color::HOT),
            )],
        ))
        .add_child(tabs)
        .id();
    let body = commands
        .spawn((
            Node {
                width: percent(100),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::new(
                    px(SIDE - metric::HAIRLINE),
                    px(SIDE - metric::HAIRLINE),
                    px(24),
                    px(14),
                ),
                ..default()
            },
            children![
                (
                    PageBody,
                    // A tab with pages inside has their row first,
                    // across both columns.
                    Node {
                        width: percent(100),
                        column_gap: px(GUTTER),
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    },
                ),
                (
                    HelpLine,
                    Node {
                        margin: UiRect::left(px(6)),
                        height: px(22),
                        ..default()
                    },
                    Text::new(""),
                    ui.regular(metric::TEXT_OPTION),
                    TextColor(color::BONE),
                ),
            ],
        ))
        .id();
    let footer = commands
        .spawn((
            Node {
                width: percent(100),
                height: px(FOOTER_HEIGHT),
                border: UiRect::top(px(metric::HAIRLINE)),
                padding: UiRect::horizontal(px(SIDE - metric::HAIRLINE)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                flex_shrink: 0.0,
                ..default()
            },
            line,
            children![
                (
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: px(22),
                        ..default()
                    },
                    children![
                        (
                            Button,
                            Hovered::default(),
                            Look::Link,
                            Focusable {
                                layer: layer::PAGE,
                                order: FOOTER_ORDER,
                            },
                            Node {
                                height: px(32),
                                align_items: AlignItems::Center,
                                column_gap: px(10),
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                            BorderColor::all(Color::NONE),
                            children![
                                keycap(ui, "Esc", color::GUNMETAL_500, color::BONE),
                                (
                                    Part::Label,
                                    Text::new("BACK"),
                                    ui.semibold(metric::TEXT_OPTION),
                                    TextColor(color::BONE),
                                ),
                            ],
                            observe(|_: On<Activate>, mut out: MessageWriter<SettingsAction>| {
                                out.write(SettingsAction::Back);
                            }),
                        ),
                        footer_button(ui, "Reset tab", 134.0, 1, SettingsAction::ResetTab),
                    ],
                ),
                (
                    Node {
                        column_gap: px(12),
                        ..default()
                    },
                    children![
                        (
                            footer_button(ui, "Revert", FOOTER_BUTTON, 2, SettingsAction::Revert),
                            NeedsChanges,
                        ),
                        (
                            footer_button(ui, "Apply", FOOTER_BUTTON, 3, SettingsAction::Apply),
                            NeedsChanges,
                            Primary,
                        ),
                    ],
                ),
            ],
        ))
        .id();
    let panel = commands
        .spawn((
            Panel,
            Node {
                width: px(PANEL_WIDTH),
                height: px(PANEL_HEIGHT),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(px(metric::HAIRLINE)),
                ..default()
            },
            BackgroundColor(color::VOID.mix(&color::GUNMETAL_900, 0.6).with_alpha(0.97)),
            line,
        ))
        .add_children(&[header, body, footer])
        .id();
    commands
        .spawn((
            DespawnOnExit(PauseScreen::Settings),
            GlobalZIndex(101),
            Node {
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            // A moderate dim over the frozen view.
            BackgroundColor(color::VOID.with_alpha(0.5)),
        ))
        .add_child(panel);
}

fn option(column: &mut ChildSpawnerCommands, ui: &UiAssets, choice: Choice, order: i32) {
    let step = move |delta: i32| {
        move |_: On<Activate>,
              mut pending: ResMut<PendingSettings>,
              resolutions: Res<Resolutions>| {
            choice.step(&mut pending.0, delta, &resolutions.0);
        }
    };
    let mut row = column.spawn((option_row(ui, choice.label(), order), choice));
    // Left and right change the value of any kind of option but a box.
    row.observe(
        move |adjust: On<Adjust>,
              mut pending: ResMut<PendingSettings>,
              resolutions: Res<Resolutions>| {
            if choice.control() != Control::Check {
                choice.step(&mut pending.0, adjust.delta, &resolutions.0);
            }
        },
    );
    match choice.control() {
        Control::Stepper => {
            row.with_child(stepper(
                ui,
                (choice, observe(step(-1))),
                (choice, ValueText),
                (choice, observe(step(1))),
            ));
        }
        Control::Check => {
            row.observe(
                move |_: On<Activate>, mut pending: ResMut<PendingSettings>| {
                    choice.toggle(&mut pending.0);
                },
            );
            row.with_child(checkbox((choice, CheckMark)));
        }
        Control::Slider { min, max, .. } => {
            row.with_child(slider(
                ui,
                (min, max),
                (
                    choice,
                    observe(
                        move |change: On<ValueChange<f32>>,
                              mut pending: ResMut<PendingSettings>| {
                            choice.set_number(&mut pending.0, change.value);
                        },
                    ),
                ),
                (choice, ValueText),
            ));
        }
        Control::List => {
            row.observe(
                move |_: On<Activate>, mut list: ResMut<OpenList>, mut open: ResMut<ListOpen>| {
                    list.0 = Some(choice);
                    open.0 = true;
                },
            );
            row.with_child(field(ui, true, (choice, FieldBox), (choice, ValueText)));
        }
    }
}

fn binding(column: &mut ChildSpawnerCommands, ui: &UiAssets, action: BindAction, order: i32) {
    column
        .spawn((
            option_row(ui, action.label(), order),
            action,
            observe(
                move |_: On<Activate>, mut rebinding: ResMut<Rebinding>, bound: Res<MouseBound>| {
                    // Not by the click that has just bound a mouse button.
                    if bound.0.is_none() {
                        rebinding.0 = Some(action);
                    }
                },
            ),
        ))
        .with_child(field(ui, false, (action, FieldBox), (action, ValueText)));
}

/// The panel's height for a tab.
fn panel_height(tab: SettingsTab) -> f32 {
    if tab.bar() == SettingsTab::Interface {
        PANEL_HEIGHT_INTERFACE
    } else {
        PANEL_HEIGHT
    }
}

/// Gives the panel the height of the tab that is showing.
fn size_panel(active: Res<ActiveSettingsTab>, mut panel: Query<&mut Node, With<Panel>>) {
    let height = px(panel_height(active.0));
    for mut node in &mut panel {
        if node.height != height {
            node.height = height;
        }
    }
}

/// Fills the body with the rows of the tab that is showing.
fn fill_page(
    active: Res<ActiveSettingsTab>,
    ui: Res<UiAssets>,
    body: Single<Entity, With<PageBody>>,
    mut commands: Commands,
    (mut rebinding, mut notice, mut list_open): (
        ResMut<Rebinding>,
        ResMut<SettingsNotice>,
        ResMut<ListOpen>,
    ),
    mut shown: Local<Option<(Entity, SettingsTab)>>,
) {
    if *shown == Some((*body, active.0)) {
        return;
    }
    if shown.is_some_and(|(entity, _)| entity == *body) {
        notice.clear();
    }
    *shown = Some((*body, active.0));
    rebinding.0 = None;
    list_open.0 = false;
    let ui = &*ui;
    commands
        .entity(*body)
        .despawn_related::<Children>()
        .with_children(|page| {
            let pages = active.0.pages();
            if !pages.is_empty() {
                page.spawn(Node {
                    width: percent(100),
                    margin: UiRect::bottom(px(8)),
                    ..default()
                })
                .with_children(|row| {
                    for &(which, label) in pages {
                        row.spawn(page_button(ui, which, label));
                    }
                });
            }
            for (side, (title, rows)) in active.0.columns().into_iter().enumerate() {
                page.spawn(Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                })
                .with_children(|column| {
                    if rows.is_empty() {
                        return;
                    }
                    column.spawn(caption(ui, title));
                    for (index, row) in rows.into_iter().enumerate() {
                        let order = (side * 100 + index) as i32;
                        match row {
                            Row::Option(choice) => option(column, ui, choice, order),
                            Row::Key(action) => binding(column, ui, action, order),
                        }
                    }
                });
            }
        });
}

/// Opens and closes the list of the option that asked for it.
fn show_list(
    (mut list, list_open): (ResMut<OpenList>, Res<ListOpen>),
    (pending, resolutions): (Res<PendingSettings>, Res<Resolutions>),
    ui: Res<UiAssets>,
    boxes: Query<(Entity, &Choice), With<FieldBox>>,
    parts: Query<Entity, With<ListPart>>,
    mut commands: Commands,
    mut shown: Local<Option<Choice>>,
) {
    // Closed from outside (Esc, a tab, an action).
    if !list_open.0 {
        list.0 = None;
    }
    if *shown == list.0 {
        return;
    }
    *shown = list.0;
    for part in &parts {
        commands.entity(part).despawn();
    }
    let Some(choice) = list.0 else {
        return;
    };
    let Some((anchor, _)) = boxes.iter().find(|(_, other)| **other == choice) else {
        return;
    };
    // Anywhere else closes it.
    commands.spawn((
        ListPart,
        DespawnOnExit(PauseScreen::Settings),
        GlobalZIndex(110),
        Button,
        Node {
            width: percent(100),
            height: percent(100),
            ..default()
        },
        observe(|_: On<Activate>, mut open: ResMut<ListOpen>| open.0 = false),
    ));
    let chosen = choice.chosen(&pending.0, &resolutions.0);
    let ui = &*ui;
    commands.entity(anchor).with_children(|anchor| {
        anchor
            .spawn((
                ListPart,
                GlobalZIndex(120),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(-metric::HAIRLINE),
                    top: px(CONTROL_HEIGHT - metric::HAIRLINE + 2.0),
                    width: px(CONTROL_WIDTH),
                    flex_direction: FlexDirection::Column,
                    border: UiRect::all(px(metric::HAIRLINE)),
                    padding: UiRect::vertical(px(3)),
                    ..default()
                },
                BackgroundColor(color::GUNMETAL_900),
                BorderColor::all(color::GUNMETAL_500),
            ))
            .with_children(|items| {
                for (index, name) in choice.items(&resolutions.0).into_iter().enumerate() {
                    let mut item = items.spawn((
                        Button,
                        Hovered::default(),
                        Look::Item,
                        Focusable {
                            layer: layer::LIST,
                            order: index as i32,
                        },
                        Node {
                            width: percent(100),
                            height: px(ITEM_HEIGHT),
                            padding: UiRect::horizontal(px(9)),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(Color::NONE),
                        BorderColor::all(Color::NONE),
                        children![(
                            Part::Label,
                            Text::new(name),
                            ui.regular(metric::TEXT_OPTION),
                            TextColor(color::BONE),
                        )],
                        observe(
                            move |_: On<Activate>,
                                  mut pending: ResMut<PendingSettings>,
                                  resolutions: Res<Resolutions>,
                                  mut open: ResMut<ListOpen>| {
                                choice.choose(&mut pending.0, index, &resolutions.0);
                                open.0 = false;
                            },
                        ),
                    ));
                    if chosen == Some(index) {
                        item.insert((Selected, FocusFirst));
                    } else if chosen.is_none() && index == 0 {
                        item.insert(FocusFirst);
                    }
                }
            });
    });
}

/// A tab of the bar, or of the pages inside one.
type AnyTab<'a> = AnyOf<(&'a SettingsTab, &'a PageTab)>;

/// Marks the tab that is showing.
fn show_tabs(
    active: Res<ActiveSettingsTab>,
    mut commands: Commands,
    tabs: Query<(Entity, AnyTab, Has<Selected>)>,
) {
    for (entity, tab, selected) in &tabs {
        // A tab of the bar is lit for every page inside it.
        let lit = match tab {
            (Some(tab), _) => *tab == active.0.bar(),
            (_, Some(page)) => page.0 == active.0,
            _ => false,
        };
        match (lit, selected) {
            (true, false) => {
                commands.entity(entity).insert(Selected);
            }
            (false, true) => {
                commands.entity(entity).remove::<Selected>();
            }
            _ => {}
        }
    }
}

/// Writes each option's value and ticks its box.
fn show_values(
    pending: Res<PendingSettings>,
    mut values: Query<(&Choice, &mut Text, &mut TextColor), With<ValueText>>,
    mut marks: Query<(&Choice, &mut Visibility), With<CheckMark>>,
) {
    for (choice, mut text, mut colour) in &mut values {
        let value = choice.value(&pending.0);
        if text.0 != value {
            text.0 = value;
        }
        let tint = if choice.enabled(&pending.0) {
            color::BONE
        } else {
            color::GUNMETAL_500
        };
        colour.set_if_neq(TextColor(tint));
    }
    for (choice, mut visibility) in &mut marks {
        visibility.set_if_neq(if choice.checked(&pending.0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// Puts each slider where its option stands.
fn show_sliders(
    pending: Res<PendingSettings>,
    sliders: Query<(Entity, &Choice, &SliderValue), With<Slider>>,
    mut commands: Commands,
) {
    for (entity, choice, value) in &sliders {
        let wanted = choice.number(&pending.0);
        if value.0 != wanted {
            commands.entity(entity).insert(SliderValue(wanted));
        }
    }
}

/// Writes each binding's key, or the prompt while it waits for one.
fn show_bindings(
    pending: Res<PendingSettings>,
    rebinding: Res<Rebinding>,
    mut values: Query<(&BindAction, &mut Text, &mut TextColor), With<ValueText>>,
    mut boxes: Query<(&BindAction, &mut BorderColor), With<FieldBox>>,
) {
    for (action, mut text, mut colour) in &mut values {
        let waiting = rebinding.0 == Some(*action);
        let label = if waiting && action.takes_mouse() {
            "KEY OR BUTTON".to_string()
        } else if waiting {
            "PRESS A KEY".to_string()
        } else {
            bind_name(action.bound(&pending.0.controls))
        };
        if text.0 != label {
            text.0 = label;
        }
        colour.set_if_neq(TextColor(if waiting { color::AMBER } else { color::BONE }));
    }
    for (action, mut border) in &mut boxes {
        let line = BorderColor::all(if rebinding.0 == Some(*action) {
            color::AMBER
        } else {
            color::GUNMETAL_600
        });
        if *border != line {
            *border = line;
        }
    }
}

/// Revert and Apply only act when something is staged; an option that
/// does not apply (the resolution in borderless) cannot be changed.
fn enable_controls(
    settings: Res<Settings>,
    pending: Res<PendingSettings>,
    mut commands: Commands,
    buttons: Query<(Entity, Has<InteractionDisabled>), With<NeedsChanges>>,
    options: Query<(Entity, &Choice, Has<InteractionDisabled>), Without<ValueText>>,
) {
    let mut enable = |entity: Entity, enabled: bool, disabled: bool| match (enabled, disabled) {
        (true, true) => {
            commands.entity(entity).remove::<InteractionDisabled>();
        }
        (false, false) => {
            commands.entity(entity).insert(InteractionDisabled);
        }
        _ => {}
    };
    let changed = *settings != pending.0;
    for (entity, disabled) in &buttons {
        enable(entity, changed, disabled);
    }
    for (entity, choice, disabled) in &options {
        enable(entity, choice.enabled(&pending.0), disabled);
    }
}

type Described<'a> = (Option<&'a Choice>, Option<&'a BindAction>, &'a Hovered);

/// The one line of help: what the screen has to say, or else what the
/// option with the focus (or under the pointer) does, or else the tab.
fn show_help(
    focus: Res<MenuFocus>,
    active: Res<ActiveSettingsTab>,
    pending: Res<PendingSettings>,
    mut notice: ResMut<SettingsNotice>,
    rows: Query<Described, With<Focusable>>,
    line: Single<(&mut Text, &mut TextColor), With<HelpLine>>,
) {
    // What was said about one row is not said about the next.
    if focus.is_changed() && !notice.error {
        notice.clear();
    }
    let describe = |(choice, action, _): Described| {
        choice
            .map(|choice| choice.help(&pending.0))
            .or(action.map(|action| action.help()))
    };
    let focused = focus.0.and_then(|entity| rows.get(entity).ok());
    let hovered = rows
        .iter()
        .find(|(choice, action, hovered)| hovered.get() && (choice.is_some() || action.is_some()));
    let (text, tint) = if notice.text.is_empty() {
        (
            focused
                .and_then(describe)
                .or(hovered.and_then(describe))
                .unwrap_or(active.0.help()),
            color::BONE,
        )
    } else if notice.error {
        (notice.text.as_str(), color::EMPTY)
    } else {
        (notice.text.as_str(), color::LOW)
    };
    let (mut line, mut colour) = line.into_inner();
    if line.0 != text {
        line.0 = text.to_owned();
    }
    colour.set_if_neq(TextColor(tint));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_option_is_on_one_page() {
        let mut seen = Vec::new();
        for tab in SettingsTab::ALL {
            for (title, rows) in tab.columns() {
                assert_eq!(title.is_empty(), rows.is_empty(), "{tab:?}");
                // A column fits the panel without scrolling.
                assert!(
                    rows.len() + usize::from(!tab.pages().is_empty()) <= 9,
                    "{tab:?} {title}"
                );
                for row in rows {
                    assert!(!seen.contains(&row), "{row:?} is on two pages");
                    seen.push(row);
                }
            }
        }
        for action in BindAction::ALL {
            assert!(seen.contains(&Row::Key(action)), "{action:?}");
        }
        assert!(seen.contains(&Row::Option(Choice::HudWeapon)));
        // The Interface tab's rows, in the guide's order.
        let [(_, left), (_, right)] = SettingsTab::Interface.columns();
        let named = |rows: &[Row]| -> Vec<&str> {
            rows.iter()
                .map(|row| match row {
                    Row::Option(choice) => choice.label(),
                    Row::Key(_) => "",
                })
                .collect()
        };
        assert_eq!(
            named(&left)[4..],
            [
                "Show HUD",
                "Vehicle condition",
                "Driving readout",
                "Shifter with HUD off"
            ]
        );
        assert_eq!(
            named(&right)[3..6],
            ["Interaction prompts", "Interaction placement", "Crosshair"]
        );
        assert!(seen.contains(&Row::Option(Choice::HeadMotion)));
    }

    #[test]
    fn reset_touches_only_its_page() {
        let mut settings = Settings::default();
        settings.interface.aim_mark = crate::core::Crosshair::Cross;
        settings.interface.interaction_placement = crate::core::InteractionPlacement::Offset;
        settings.interface.vehicle_condition = crate::core::VehicleCondition::Off;
        settings.interface.shifter_with_hud_off = true;
        settings.audio.master = 0.2;
        SettingsTab::Interface.reset(&mut settings);
        assert_eq!(settings.interface, InterfaceSettings::default());
        assert_eq!(settings.audio.master, 0.2);
        // The pages of Controls each reset their own.
        let fresh = ControlSettings::default();
        settings.controls.mouse_sensitivity = 2.0;
        settings.controls.aim_toggle = true;
        settings.controls.steering_help = false;
        settings.controls.weapon_keys.fire_mode = KeyCode::KeyN;
        settings.controls.keys.jump = KeyCode::KeyN;
        SettingsTab::MouseLean.reset(&mut settings);
        assert_eq!(settings.controls.mouse_sensitivity, 1.0);
        assert!(!settings.controls.aim_toggle);
        assert!(!settings.controls.steering_help);
        assert_eq!(settings.controls.weapon_keys.fire_mode, KeyCode::KeyN);
        SettingsTab::Weapons.reset(&mut settings);
        assert_eq!(settings.controls.weapon_keys, fresh.weapon_keys);
        assert_eq!(settings.controls.keys.jump, KeyCode::KeyN);
        SettingsTab::Assists.reset(&mut settings);
        assert!(settings.controls.steering_help);
        assert_eq!(settings.controls.keys.jump, KeyCode::KeyN);
    }

    #[test]
    fn only_a_new_mode_is_put_on_trial() {
        let windowed = VideoSettings::default();
        let mut other = windowed.clone();
        other.vsync = !other.vsync;
        other.fov_degrees = 90.0;
        assert!(!mode_differs(&windowed, &other));
        let mut borderless = windowed.clone();
        borderless.display_mode = DisplayMode::Borderless;
        // Borderless takes the desktop's size whatever is stored.
        let mut resized = borderless.clone();
        resized.resolution = UVec2::new(1280, 720);
        assert!(!mode_differs(&borderless, &resized));
        let mut exclusive = borderless.clone();
        exclusive.display_mode = DisplayMode::Fullscreen;
        assert!(mode_differs(&borderless, &exclusive));
    }
}
