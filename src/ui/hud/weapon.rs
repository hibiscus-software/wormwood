/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Weapon, bottom right: name and rounds in the magazine, fire selector
//! and reserve, throwables and cartridge, on a translucent dark panel
//! with two dividers. The game writes [`HudWeapon`]; with nothing in hand
//! there is no panel. The player's weapon in the hands is shown
//! ([`follow_player`], from `player::weapon::state`): its name, its
//! selector and its rounds (handoff W4). How much is said of the rounds
//! is the player's choice (`Settings.interface.ammo_readout`): the
//! count, or only what they have looked at, in words ([`shown_to`]). The
//! debug module can set an example instead.

use bevy::prelude::*;

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    visibility::{HudGroup, Ink, hud_text},
};
use crate::{
    core::{AmmoReadout, Settings},
    inventory::{
        Definitions, Items,
        ammo::{self, Estimate},
        defs::weapon as defs,
        fitting,
        instance::{Chamber, Holder, ItemId, Known},
    },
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
const RESERVE_WIDTH: f32 = 34.0;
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
    /// The rounds are counted: there is a magazine in the weapon and
    /// its holder knows what is in it. Without, the figures are a dash.
    pub counted: bool,
    /// How full the magazine is, in words, in place of the count: what
    /// is shown of a magazine that was looked at and not counted.
    pub estimate: Option<Estimate>,
    /// Whether a round is in the chamber; nothing if the holder cannot
    /// say.
    pub chambered: Option<bool>,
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
            estimate: None,
            chambered: Some(true),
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

/// The colour of the magazine in words: as the count's.
fn estimate_color(estimate: Estimate) -> Color {
    match estimate {
        Estimate::Full | Estimate::AboutHalf => color::HOT,
        Estimate::NearlyEmpty => color::LOW,
        Estimate::Empty => color::EMPTY,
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
    /// "+1" beside the count: a round in the chamber.
    Chamber,
    /// The magazine in words.
    Estimate,
    Reserve,
    Calibre,
    Mode(FireMode),
    Frag,
    Smoke,
}

/// The box a figure is set in: put away with its figure.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct Boxed(WeaponText);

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
        Boxed(kind),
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
                            text(
                                WeaponText::Estimate,
                                ui.semibold(layout.len(15.0)),
                                color::HOT
                            ),
                            text(
                                WeaponText::Chamber,
                                ui.semibold(layout.len(13.0)),
                                color::HOT
                            ),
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

/// What a holder can say of the chamber of their weapon: what is in it
/// if they count everything, and otherwise only if they saw it go in
/// and have not fired more than a few rounds since.
fn chambered(chamber: Chamber, known: Known, readout: AmmoReadout) -> Option<bool> {
    let live = matches!(chamber, Chamber::Live(_));
    match (readout, known) {
        (AmmoReadout::Exact, _) => Some(live),
        (AmmoReadout::Checked, Known::Counted { since, .. }) if since <= ammo::FORGOTTEN_AFTER => {
            Some(live)
        }
        (AmmoReadout::Checked, _) => None,
    }
}

/// The panel for a weapon of the inventory as it is now, with nothing
/// said of its rounds but what somebody has looked at: what it shows
/// to nobody in particular.
#[cfg(test)]
pub fn shown(items: &Items, defs: &Definitions, id: ItemId) -> Option<Weapon> {
    shown_to(items, defs, id, None, AmmoReadout::Checked)
}

/// The panel for a weapon of the inventory as it is now, for whoever
/// holds it, saying as much of its rounds as `readout` allows.
pub fn shown_to(
    items: &Items,
    defs: &Definitions,
    id: ItemId,
    holder: Option<Holder>,
    readout: AmmoReadout,
) -> Option<Weapon> {
    let item = items.get(id)?;
    let weapon = defs.get(item.def).weapon.as_ref()?;
    let fire_modes: Vec<FireMode> = weapon
        .fire_modes
        .iter()
        .map(|mode| (*mode).into())
        .collect();
    // The magazine in the well, and what it holds.
    let magazine = weapon
        .action
        .as_ref()
        .and_then(|action| {
            let def = defs.get(item.def);
            def.slots.iter().position(|slot| slot.id == action.magazine)
        })
        .and_then(|slot| fitting::in_slot(items, id, slot as u8))
        .and_then(|magazine| items.get(magazine));
    let capacity = magazine
        .and_then(|magazine| defs.get(magazine.def).magazine.as_ref())
        .map_or(0, |magazine| magazine.capacity);
    let exact = readout == AmmoReadout::Exact;
    Some(Weapon {
        name: fitting::name(items, defs, id),
        calibre: weapon
            .calibre_name
            .clone()
            .unwrap_or_else(|| weapon.calibre.clone()),
        rounds: magazine.map_or(0, |magazine| magazine.rounds.len() as u32),
        capacity: u32::from(capacity),
        // Counting what is in every pocket is not looking at it.
        reserve: holder.filter(|_| exact).map_or(0, |holder| {
            ammo::reserve(items, defs, holder, &weapon.calibre, id)
        }),
        fire_mode: fitting::fire_mode(items, defs, id)
            .map(FireMode::from)
            .or(fire_modes.first().copied())
            .unwrap_or_default(),
        fire_modes,
        frag: 0,
        smoke: 0,
        counted: exact && magazine.is_some(),
        estimate: magazine
            .filter(|_| !exact)
            .and_then(|magazine| ammo::estimate(magazine.known, capacity)),
        chambered: weapon
            .action
            .as_ref()
            .and_then(|_| chambered(item.chamber, item.known, readout)),
    })
}

/// The player's weapon state and who they are as a holder.
type Armed<'a> = (&'a WeaponState, Option<&'a Holder>);
/// The boxes the figures are set in.
type Boxes<'a> = (&'a Boxed, &'a mut Node);
type NotText = (Without<WeaponText>, Without<ThrowableIcon>);

/// Shows the weapon in the player's hands. Only what it last wrote is
/// taken back, so an example the debug module set stays.
fn follow_player(
    (items, defs): (Option<Res<Items>>, Option<Res<Definitions>>),
    settings: Option<Res<Settings>>,
    player: Option<Single<Armed, With<Player>>>,
    mut hud: ResMut<HudWeapon>,
    mut wrote: Local<Option<Weapon>>,
) {
    let (Some(items), Some(defs), Some(player)) = (items, defs, player) else {
        return;
    };
    let (state, holder) = *player;
    let readout = settings.map_or(AmmoReadout::Exact, |settings| {
        settings.interface.ammo_readout
    });
    let now = state
        .in_hands()
        .and_then(|id| shown_to(&items, &defs, id, holder.copied(), readout));
    if *wrote != now {
        hud.0 = now.clone();
        *wrote = now;
    }
}

fn update_weapon(
    weapon: Res<HudWeapon>,
    layout: Res<HudLayout>,
    mut texts: Query<(&WeaponText, &mut Text, &mut Ink, &mut Node), Without<ThrowableIcon>>,
    mut boxes: Query<Boxes, NotText>,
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
            // In words, in place of the count and what it is out of.
            WeaponText::Estimate => match weapon.estimate {
                Some(estimate) => (
                    estimate.label().to_uppercase(),
                    estimate_color(estimate),
                    true,
                ),
                None => (String::new(), color::HOT, false),
            },
            WeaponText::Rounds | WeaponText::Capacity if weapon.estimate.is_some() => {
                (String::new(), color::BONE, false)
            }
            WeaponText::Chamber => match weapon.chambered {
                Some(true) => ("+1".into(), color::HOT, true),
                Some(false) => ("+0".into(), color::BONE.with_alpha(dim), true),
                None => (String::new(), color::BONE, false),
            },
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

    // The boxes of the count give their room to the words.
    for (boxed, mut node) in &mut boxes {
        let put_away = weapon.estimate.is_some()
            && matches!(boxed.0, WeaponText::Rounds | WeaponText::Capacity);
        let display = if put_away {
            Display::None
        } else {
            Display::Flex
        };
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

    /// The rifle with thirty in its magazine, in somebody's hands with
    /// more in their pockets: counted to the round on Exact; on Checked
    /// in words, and only while the count is fresh.
    #[test]
    fn the_rounds_are_counted_or_said_in_words() {
        use crate::inventory::{
            fitting::{Builds, assemble},
            instance::{Location, WeaponSlot},
            storage::Grid,
        };
        let defs = Definitions::from_repository();
        let builds = Builds::from_repository(&defs);
        let mut items = Items::default();
        let holder = Holder(1);
        let slot = WeaponSlot::Sling;
        let rifle = assemble(
            &mut items,
            &defs,
            &builds.0[0],
            Location::Slung(holder, slot),
        );
        items.raise(holder, slot);
        let m855 = defs.find("AMMO_556X45_M855").unwrap();
        let magazine = fitting::slots(&items, &defs, rifle)
            .into_iter()
            .filter_map(|slot| slot.part)
            .find(|part| defs.get(items.get(*part).unwrap().def).magazine.is_some())
            .unwrap();
        let look =
            |items: &Items, readout| shown_to(items, &defs, rifle, Some(holder), readout).unwrap();

        // As it is made: an empty magazine nobody has looked into.
        let exact = look(&items, AmmoReadout::Exact);
        assert_eq!((exact.rounds, exact.capacity, exact.counted), (0, 30, true));
        assert_eq!((exact.chambered, exact.estimate), (Some(false), None));
        assert_eq!(exact.rounds_color(), color::EMPTY);
        let checked = look(&items, AmmoReadout::Checked);
        assert_eq!(
            (checked.counted, checked.estimate, checked.chambered),
            (false, None, None)
        );

        // Filled by hand (so counted), and a spare one and loose rounds
        // in a pocket.
        items.fill_magazine(magazine, m855, 30);
        let pmag = defs.find("MAG_MAGPUL_PMAG_30_AR_M4_GEN_M3_BLK").unwrap();
        let spare = items.create(
            &defs,
            pmag,
            0,
            Location::Cell(Grid::Pocket(holder, 0), 0, 0),
        );
        items.fill_magazine(spare, m855, 20);
        let loose = items.create(
            &defs,
            m855,
            0,
            Location::Cell(Grid::Pocket(holder, 1), 0, 0),
        );
        items.feed(loose, |_| ());
        let stack = items.get(loose).unwrap().count;
        let exact = look(&items, AmmoReadout::Exact);
        assert_eq!((exact.rounds, exact.reserve), (30, 20 + u32::from(stack)));
        assert_eq!(exact.rounds_color(), color::HOT);
        let checked = look(&items, AmmoReadout::Checked);
        assert_eq!(checked.estimate, Some(Estimate::Full));
        assert_eq!((checked.counted, checked.reserve), (false, 0));

        // Rounds go: the count follows on Exact; on Checked it is kept
        // for a few and then no longer said.
        items.feed(magazine, |rounds| rounds.truncate(27));
        assert_eq!(look(&items, AmmoReadout::Exact).rounds, 27);
        assert_eq!(
            look(&items, AmmoReadout::Checked).estimate,
            Some(Estimate::Full)
        );
        items.feed(magazine, |rounds| rounds.truncate(26));
        assert_eq!(look(&items, AmmoReadout::Exact).rounds, 26);
        assert_eq!(look(&items, AmmoReadout::Checked).estimate, None);

        // Looked at again (a magazine check): in words.
        for (left, said) in [
            (26, Estimate::Full),
            (15, Estimate::AboutHalf),
            (9, Estimate::AboutHalf),
            (8, Estimate::NearlyEmpty),
            (1, Estimate::NearlyEmpty),
            (0, Estimate::Empty),
        ] {
            items.feed(magazine, |rounds| rounds.truncate(left));
            items.set_known(
                magazine,
                Known::Counted {
                    rounds: left as u16,
                    since: 0,
                },
            );
            assert_eq!(
                look(&items, AmmoReadout::Checked).estimate,
                Some(said),
                "{left}"
            );
        }
        assert_eq!(estimate_color(Estimate::NearlyEmpty), color::LOW);

        // The chamber: said on Checked only once it has been seen.
        items.set_chamber(rifle, Chamber::Live(m855));
        assert_eq!(look(&items, AmmoReadout::Exact).chambered, Some(true));
        assert_eq!(look(&items, AmmoReadout::Checked).chambered, None);
        items.set_known(
            rifle,
            Known::Counted {
                rounds: 0,
                since: 0,
            },
        );
        assert_eq!(look(&items, AmmoReadout::Checked).chambered, Some(true));
        items.forget(rifle, 4);
        assert_eq!(look(&items, AmmoReadout::Checked).chambered, None);

        // No magazine in it: nothing to count, on either.
        fitting::remove(&mut items, magazine).unwrap();
        let exact = look(&items, AmmoReadout::Exact);
        assert_eq!((exact.counted, exact.rounds, exact.capacity), (false, 0, 0));
        assert_eq!(exact.chambered, Some(true));
        // What came out is carried no longer in the weapon... it lies
        // nowhere a holder has it, so the reserve is as it was.
        assert_eq!(exact.reserve, 20 + u32::from(stack));
    }

    #[test]
    fn unarmed_is_the_default() {
        assert_eq!(HudWeapon::default(), HudWeapon(None));
    }
}
