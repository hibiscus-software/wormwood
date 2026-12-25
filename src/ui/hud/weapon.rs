/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Weapon, bottom right: name and rounds in the magazine, fire selector
//! and reserve, throwables and cartridge, on a translucent dark panel
//! with two dividers. The game writes [`HudWeapon`]; with nothing in hand
//! there is no panel. The player's weapon in the hands is shown
//! ([`follow_player`], from `player::weapon::state`): its name and its
//! selector. Nothing counts rounds until W4, so its figures are a dash
//! ([`Weapon::counted`]). The debug module can set an example instead.

use bevy::prelude::*;

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    visibility::{HudGroup, Ink, hud_text},
};
use crate::{
    inventory::{Definitions, Items, defs::weapon as defs, fitting},
    player::{Player, weapon::state::WeaponState},
    ui::theme::{UiAssets, color, metric},
};

/// What stands for a figure nothing counts yet.
const DASH: &str = "\u{2013}";

const GROUP: HudGroup = HudGroup::Weapon;
pub(super) const WIDTH: f32 = 232.0;
/// The three rows; together the panel's 100.
const AMMO_ROW: f32 = 39.0;
const MODE_ROW: f32 = 31.0;
const ITEM_ROW: f32 = 30.0;
const PAD: f32 = 12.0;
/// Boxes of a fixed width, so figures keep their place as they change.
const ROUNDS_WIDTH: f32 = 50.0;
const CAPACITY_WIDTH: f32 = 36.0;
const RESERVE_WIDTH: f32 = 28.0;
const THROWABLE_WIDTH: f32 = 46.0;
const ICON: f32 = 18.0;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FireMode {
    Safe,
    #[default]
    Semi,
    Burst,
    Auto,
}

impl From<defs::FireMode> for FireMode {
    fn from(mode: defs::FireMode) -> Self {
        match mode {
            defs::FireMode::Safe => Self::Safe,
            defs::FireMode::Semi => Self::Semi,
            defs::FireMode::Burst => Self::Burst,
            defs::FireMode::Auto => Self::Auto,
        }
    }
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

/// Everything the panel shows for the weapon in hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Weapon {
    pub name: String,
    pub calibre: String,
    /// Rounds in the magazine, and what the magazine holds.
    pub rounds: u32,
    pub capacity: u32,
    /// Compatible rounds carried outside the weapon, counted once.
    pub reserve: u32,
    pub fire_mode: FireMode,
    /// The selector positions this weapon has, in display order.
    pub fire_modes: Vec<FireMode>,
    pub frag: u32,
    pub smoke: u32,
    /// The rounds are counted. Until they are (W4) the three figures
    /// show a dash.
    pub counted: bool,
}

impl Weapon {
    /// The rifle of the guide's reference frames, for looking at the panel.
    pub fn example() -> Self {
        Self {
            name: "AK-74".into(),
            calibre: "5.45\u{d7}39".into(),
            rounds: 24,
            capacity: 30,
            reserve: 90,
            fire_mode: FireMode::Auto,
            fire_modes: vec![FireMode::Safe, FireMode::Semi, FireMode::Auto],
            frag: 2,
            smoke: 1,
            counted: true,
        }
    }

    /// The colour of the count in the magazine: warm white, amber at or
    /// below a fifth of the magazine, red when empty.
    fn rounds_color(&self) -> Color {
        if !self.counted {
            color::BONE
        } else if self.rounds == 0 {
            color::EMPTY
        } else if self.rounds as f32 <= self.capacity as f32 * metric::HUD_LOW {
            color::LOW
        } else {
            color::HOT
        }
    }
}

/// The weapon in hand, if any.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Default)]
pub struct HudWeapon(pub Option<Weapon>);

/// Which value a text of the panel shows.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum WeaponText {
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
enum ThrowableIcon {
    Frag,
    Smoke,
}

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudWeapon>().add_systems(
            Update,
            (
                spawn_weapon.run_if(rebuild).in_set(HudSystems::Build),
                follow_player.before(HudSystems::Decide),
                update_weapon.in_set(HudSystems::Fill),
            ),
        );
    }
}

fn row(layout: &HudLayout, height: f32, divider: bool) -> impl Bundle {
    (
        Node {
            width: percent(100),
            height: layout.px(height),
            border: UiRect::top(px(if divider { metric::HAIRLINE } else { 0.0 })),
            padding: UiRect::horizontal(layout.px(PAD)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
        Ink::edge(GROUP, layout.line()),
    )
}

fn group(layout: &HudLayout, gap: f32, align: AlignItems) -> Node {
    Node {
        align_items: align,
        column_gap: layout.px(gap),
        ..default()
    }
}

/// A text of the panel; `update_weapon` sets what it says and its colour.
fn text(kind: WeaponText, font: TextFont, tint: Color) -> impl Bundle {
    (kind, hud_text(GROUP, "", font, tint))
}

/// A text set against the right edge of a box `width` wide.
fn figure(
    layout: &HudLayout,
    width: f32,
    kind: WeaponText,
    font: TextFont,
    tint: Color,
) -> impl Bundle {
    (
        Node {
            width: layout.px(width),
            justify_content: JustifyContent::FlexEnd,
            ..default()
        },
        children![text(kind, font, tint)],
    )
}

fn throwable(
    ui: &UiAssets,
    layout: &HudLayout,
    icon: ThrowableIcon,
    count: WeaponText,
) -> impl Bundle {
    let image = match icon {
        ThrowableIcon::Frag => &ui.grenade_frag,
        ThrowableIcon::Smoke => &ui.grenade_smoke,
    }
    .clone();
    (
        Node {
            width: layout.px(THROWABLE_WIDTH),
            align_items: AlignItems::Center,
            column_gap: layout.px(4.0),
            ..default()
        },
        children![
            (
                icon,
                Node {
                    width: layout.px(ICON),
                    height: layout.px(ICON),
                    ..default()
                },
                ImageNode {
                    image,
                    color: color::HOT,
                    ..default()
                },
                Ink::new(GROUP, color::HOT),
            ),
            text(count, ui.semibold(layout.len(13.0)), color::HOT),
        ],
    )
}

fn spawn_weapon(mut commands: Commands, ui: Res<UiAssets>, layout: Res<HudLayout>) {
    let layout = &*layout;
    let small = ui.semibold(layout.len(12.0));
    let mode = |mode: FireMode| text(WeaponText::Mode(mode), small.clone(), color::BONE);
    commands.spawn((
        HudRoot(GROUP),
        GlobalZIndex(HUD_Z),
        Node {
            position_type: PositionType::Absolute,
            right: px(metric::HUD_MARGIN_X),
            bottom: px(metric::HUD_MARGIN_Y),
            width: layout.px(WIDTH),
            flex_direction: FlexDirection::Column,
            border: UiRect::all(px(metric::HAIRLINE)),
            ..default()
        },
        Ink::panel(GROUP, layout.fill(), layout.line()),
        children![
            (
                row(layout, AMMO_ROW, false),
                children![
                    text(WeaponText::Name, ui.semibold(layout.len(15.0)), color::HOT),
                    (
                        group(layout, 0.0, AlignItems::Baseline),
                        children![
                            figure(
                                layout,
                                ROUNDS_WIDTH,
                                WeaponText::Rounds,
                                ui.semibold(layout.len(29.0)),
                                color::HOT
                            ),
                            figure(
                                layout,
                                CAPACITY_WIDTH,
                                WeaponText::Capacity,
                                ui.regular(layout.len(15.0)),
                                color::BONE
                            ),
                        ],
                    ),
                ],
            ),
            (
                row(layout, MODE_ROW, true),
                children![
                    (
                        group(layout, 9.0, AlignItems::Center),
                        children![
                            mode(FireMode::Safe),
                            mode(FireMode::Semi),
                            mode(FireMode::Burst),
                            mode(FireMode::Auto),
                        ],
                    ),
                    (
                        group(layout, 0.0, AlignItems::Baseline),
                        children![
                            hud_text(GROUP, "RESERVE", small.clone(), color::BONE),
                            figure(
                                layout,
                                RESERVE_WIDTH,
                                WeaponText::Reserve,
                                ui.semibold(layout.len(15.0)),
                                color::HOT
                            ),
                        ],
                    ),
                ],
            ),
            (
                row(layout, ITEM_ROW, true),
                children![
                    (
                        group(layout, 0.0, AlignItems::Center),
                        children![
                            throwable(&ui, layout, ThrowableIcon::Frag, WeaponText::Frag),
                            throwable(&ui, layout, ThrowableIcon::Smoke, WeaponText::Smoke),
                        ],
                    ),
                    text(
                        WeaponText::Calibre,
                        ui.regular(layout.len(12.0)),
                        color::BONE
                    ),
                ],
            ),
        ],
    ));
}

/// The panel for a weapon of the inventory as it is now.
pub fn shown(
    items: &Items,
    defs: &Definitions,
    id: crate::inventory::instance::ItemId,
) -> Option<Weapon> {
    let item = items.get(id)?;
    let weapon = defs.get(item.def).weapon.as_ref()?;
    let fire_modes: Vec<FireMode> = weapon
        .fire_modes
        .iter()
        .map(|mode| (*mode).into())
        .collect();
    Some(Weapon {
        name: fitting::name(items, defs, id),
        calibre: weapon
            .calibre_name
            .clone()
            .unwrap_or_else(|| weapon.calibre.clone()),
        rounds: 0,
        capacity: 0,
        reserve: 0,
        fire_mode: fitting::fire_mode(items, defs, id)
            .map(FireMode::from)
            .or(fire_modes.first().copied())
            .unwrap_or_default(),
        fire_modes,
        frag: 0,
        smoke: 0,
        counted: false,
    })
}

/// Shows the weapon in the player's hands. Only what it last wrote is
/// taken back, so an example the debug module set stays.
fn follow_player(
    (items, defs): (Option<Res<Items>>, Option<Res<Definitions>>),
    player: Option<Single<&WeaponState, With<Player>>>,
    mut hud: ResMut<HudWeapon>,
    mut wrote: Local<Option<Weapon>>,
) {
    let (Some(items), Some(defs), Some(player)) = (items, defs, player) else {
        return;
    };
    let now = player.in_hands().and_then(|id| shown(&items, &defs, id));
    if *wrote != now {
        hud.0 = now.clone();
        *wrote = now;
    }
}

fn update_weapon(
    weapon: Res<HudWeapon>,
    layout: Res<HudLayout>,
    mut texts: Query<(&WeaponText, &mut Text, &mut Ink, &mut Node), Without<ThrowableIcon>>,
    mut icons: Query<(&ThrowableIcon, &mut Ink)>,
) {
    // Nothing in hand: the panel is not shown, and keeps what it said.
    let Some(weapon) = &weapon.0 else {
        return;
    };
    let dim = layout.dim();
    let counted = |count: u32| color::HOT.with_alpha(if count == 0 { dim } else { 1.0 });

    for (kind, mut text, mut ink, mut node) in &mut texts {
        let (value, tint, shown) = match *kind {
            WeaponText::Name => (weapon.name.to_uppercase(), color::HOT, true),
            WeaponText::Rounds if !weapon.counted => (DASH.into(), weapon.rounds_color(), true),
            WeaponText::Capacity if !weapon.counted => (format!("/ {DASH}"), color::BONE, true),
            WeaponText::Reserve if !weapon.counted => (DASH.into(), color::BONE, true),
            WeaponText::Rounds => (weapon.rounds.to_string(), weapon.rounds_color(), true),
            WeaponText::Capacity => (format!("/ {}", weapon.capacity), color::BONE, true),
            WeaponText::Reserve => (weapon.reserve.to_string(), color::HOT, true),
            WeaponText::Calibre => (weapon.calibre.clone(), color::BONE, true),
            WeaponText::Mode(mode) => {
                let active = mode == weapon.fire_mode;
                (
                    mode.label().to_string(),
                    if active {
                        color::HOT
                    } else {
                        color::BONE.with_alpha(dim)
                    },
                    weapon.fire_modes.contains(&mode) || active,
                )
            }
            WeaponText::Frag => (weapon.frag.to_string(), counted(weapon.frag), true),
            WeaponText::Smoke => (weapon.smoke.to_string(), counted(weapon.smoke), true),
        };
        if text.0 != value {
            text.0 = value;
        }
        if ink.color != tint {
            ink.color = tint;
        }
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }

    for (icon, mut ink) in &mut icons {
        let tint = counted(match icon {
            ThrowableIcon::Frag => weapon.frag,
            ThrowableIcon::Smoke => weapon.smoke,
        });
        if ink.color != tint {
            ink.color = tint;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_count_warns_at_a_fifth_and_at_nothing() {
        let mut weapon = Weapon::example();
        assert_eq!(weapon.rounds_color(), color::HOT);
        weapon.rounds = 7;
        assert_eq!(weapon.rounds_color(), color::HOT);
        weapon.rounds = 6;
        assert_eq!(weapon.rounds_color(), color::LOW);
        weapon.rounds = 0;
        assert_eq!(weapon.rounds_color(), color::EMPTY);
        // An empty magazine does not move the selector.
        assert_eq!(weapon.fire_mode, FireMode::Auto);
        assert_eq!(AMMO_ROW + MODE_ROW + ITEM_ROW, 100.0);
    }

    #[test]
    fn unarmed_is_the_default() {
        assert_eq!(HudWeapon::default(), HudWeapon(None));
    }
}
