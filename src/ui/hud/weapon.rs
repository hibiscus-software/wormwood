/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Weapon block, bottom right: rounds in the magazine, fire selector, reserve,
//! grenades and calibre. The game writes [`HudWeapon`]; nothing does yet
//! (there are no weapons), so the block shows its placeholder rifle.

use bevy::prelude::*;

use super::{HUD_Z, HudRoot};
use crate::ui::theme::{UiAssets, color, hud_shadow, hud_shadow_faded, level_color, metric};

const WIDTH: f32 = 208.0;
const AMMO_ROW: f32 = 34.0;
const ROW: f32 = 24.0;
const PAD: f32 = 10.0;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FireMode {
    Safe,
    #[default]
    Semi,
    Burst,
    Auto,
}

impl FireMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Safe => "SAFE",
            Self::Semi => "SEMI",
            Self::Burst => "BURST",
            Self::Auto => "AUTO",
        }
    }
}

/// Everything the weapon block shows for the weapon in hand.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct HudWeapon {
    pub name: String,
    pub calibre: String,
    /// Rounds in the magazine, and what the magazine holds.
    pub rounds: u32,
    pub capacity: u32,
    /// Rounds carried outside the weapon.
    pub reserve: u32,
    pub fire_mode: FireMode,
    /// The selector positions this weapon has, in display order.
    pub fire_modes: Vec<FireMode>,
    pub frag: u32,
    pub smoke: u32,
}

impl Default for HudWeapon {
    /// Placeholder rifle so the block has something to show before the game sets it.
    fn default() -> Self {
        Self {
            name: "AK-74".into(),
            calibre: "5.45\u{d7}39".into(),
            rounds: 30,
            capacity: 30,
            reserve: 90,
            fire_mode: FireMode::Semi,
            fire_modes: vec![FireMode::Safe, FireMode::Semi, FireMode::Auto],
            frag: 0,
            smoke: 0,
        }
    }
}

impl HudWeapon {
    fn magazine_fraction(&self) -> f32 {
        if self.capacity > 0 {
            self.rounds as f32 / self.capacity as f32
        } else {
            0.0
        }
    }
}

/// Which value a text node in the block shows.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponText {
    Name,
    Rounds,
    Capacity,
    Reserve,
    Calibre,
    Mode(FireMode),
    Frag,
    Smoke,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrenadeIcon {
    Frag,
    Smoke,
}

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudWeapon>()
            .add_systems(Startup, spawn_weapon)
            .add_systems(Update, update_weapon.run_if(resource_changed::<HudWeapon>));
    }
}

fn line() -> Color {
    color::STEEL.with_alpha(metric::HUD_LINE_ALPHA)
}

fn row(height: f32, divider: bool) -> Node {
    Node {
        width: percent(100),
        height: px(height),
        border: UiRect::top(px(if divider { metric::HAIRLINE } else { 0.0 })),
        padding: UiRect::horizontal(px(PAD - metric::HAIRLINE)),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    }
}

fn group(gap: f32, align: AlignItems) -> Node {
    Node {
        align_items: align,
        column_gap: px(gap),
        ..default()
    }
}

/// A text node; its content, colour and visibility are set by `update_weapon`.
fn text(kind: WeaponText, font: TextFont, tint: Color) -> impl Bundle {
    (kind, Text::new(""), font, TextColor(tint), hud_shadow())
}

fn grenade(ui: &UiAssets, icon: GrenadeIcon, count: WeaponText) -> impl Bundle {
    let image = match icon {
        GrenadeIcon::Frag => &ui.grenade_frag,
        GrenadeIcon::Smoke => &ui.grenade_smoke,
    }
    .clone();
    (
        Node {
            width: px(40),
            align_items: AlignItems::Center,
            column_gap: px(2),
            ..default()
        },
        children![
            (
                icon,
                Node {
                    width: px(16),
                    height: px(16),
                    ..default()
                },
                ImageNode {
                    image,
                    color: color::HOT,
                    ..default()
                },
            ),
            text(count, ui.semibold(11.0), color::HOT),
        ],
    )
}

fn spawn_weapon(mut commands: Commands, ui: Res<UiAssets>) {
    commands.spawn((
        HudRoot,
        GlobalZIndex(HUD_Z),
        Node {
            position_type: PositionType::Absolute,
            right: px(metric::HUD_MARGIN),
            bottom: px(metric::HUD_MARGIN),
            width: px(WIDTH),
            flex_direction: FlexDirection::Column,
            border: UiRect::all(px(metric::HAIRLINE)),
            ..default()
        },
        BackgroundColor(color::VOID.with_alpha(metric::HUD_FILL_ALPHA)),
        BorderColor::all(line()),
        children![
            (
                row(AMMO_ROW - metric::HAIRLINE, false),
                children![
                    text(WeaponText::Name, ui.semibold(12.0), color::HOT),
                    (
                        group(5.0, AlignItems::Baseline),
                        children![
                            text(WeaponText::Rounds, ui.semibold(22.0), color::HOT),
                            text(WeaponText::Capacity, ui.regular(12.0), color::BONE),
                        ],
                    ),
                ],
            ),
            (
                row(ROW, true),
                BorderColor::all(line()),
                children![
                    (
                        group(9.0, AlignItems::Center),
                        children![
                            text(
                                WeaponText::Mode(FireMode::Safe),
                                ui.semibold(10.0),
                                color::BONE
                            ),
                            text(
                                WeaponText::Mode(FireMode::Semi),
                                ui.semibold(10.0),
                                color::BONE
                            ),
                            text(
                                WeaponText::Mode(FireMode::Burst),
                                ui.semibold(10.0),
                                color::BONE
                            ),
                            text(
                                WeaponText::Mode(FireMode::Auto),
                                ui.semibold(10.0),
                                color::BONE
                            ),
                        ],
                    ),
                    (
                        group(5.0, AlignItems::Center),
                        children![
                            (
                                Text::new("RESERVE"),
                                ui.semibold(10.0),
                                TextColor(color::BONE),
                                hud_shadow(),
                            ),
                            text(WeaponText::Reserve, ui.semibold(11.0), color::HOT),
                        ],
                    ),
                ],
            ),
            (
                row(ROW - metric::HAIRLINE, true),
                BorderColor::all(line()),
                children![
                    (
                        Node {
                            margin: UiRect::left(px(-2)),
                            ..group(0.0, AlignItems::Center)
                        },
                        children![
                            grenade(&ui, GrenadeIcon::Frag, WeaponText::Frag),
                            grenade(&ui, GrenadeIcon::Smoke, WeaponText::Smoke),
                        ],
                    ),
                    text(WeaponText::Calibre, ui.regular(10.0), color::BONE),
                ],
            ),
        ],
    ));
}

fn update_weapon(
    weapon: Res<HudWeapon>,
    mut texts: Query<(
        &WeaponText,
        &mut Text,
        &mut TextColor,
        &mut TextShadow,
        &mut Node,
    )>,
    mut icons: Query<(&GrenadeIcon, &mut ImageNode)>,
) {
    let dim = metric::HUD_DIM_ALPHA;
    let count_alpha = |count: u32| if count == 0 { dim } else { 1.0 };

    for (kind, mut text, mut tint, mut shadow, mut node) in &mut texts {
        // (content, colour, alpha, shown)
        let (value, colour, alpha, shown) = match *kind {
            WeaponText::Name => (weapon.name.to_uppercase(), color::HOT, 1.0, true),
            WeaponText::Rounds => (
                weapon.rounds.to_string(),
                level_color(weapon.magazine_fraction()),
                1.0,
                true,
            ),
            WeaponText::Capacity => (format!("/ {}", weapon.capacity), color::BONE, 1.0, true),
            WeaponText::Reserve => (weapon.reserve.to_string(), color::HOT, 1.0, true),
            WeaponText::Calibre => (weapon.calibre.clone(), color::BONE, 1.0, true),
            WeaponText::Mode(mode) => {
                let active = mode == weapon.fire_mode;
                (
                    mode.label().to_string(),
                    if active { color::HOT } else { color::BONE },
                    if active { 1.0 } else { dim },
                    weapon.fire_modes.contains(&mode) || active,
                )
            }
            WeaponText::Frag => (
                weapon.frag.to_string(),
                color::HOT,
                count_alpha(weapon.frag),
                true,
            ),
            WeaponText::Smoke => (
                weapon.smoke.to_string(),
                color::HOT,
                count_alpha(weapon.smoke),
                true,
            ),
        };
        if text.0 != value {
            text.0 = value;
        }
        tint.set_if_neq(TextColor(colour.with_alpha(alpha)));
        let faded = hud_shadow_faded(alpha);
        if shadow.color != faded.color {
            shadow.color = faded.color;
        }
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }

    for (icon, mut image) in &mut icons {
        let count = match icon {
            GrenadeIcon::Frag => weapon.frag,
            GrenadeIcon::Smoke => weapon.smoke,
        };
        let tint = color::HOT.with_alpha(count_alpha(count));
        if image.color != tint {
            image.color = tint;
        }
    }
}
