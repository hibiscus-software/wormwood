/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! At the aim point (`docs/ui/WORMWOOD_UI_V3.md`, section 4; handoff U1):
//! the crosshair, and the space about it, which has one owner at a time.
//!
//! The crosshair is a dot, a cross or both (`Settings.interface.aim_mark`),
//! there only while the look rests on something that can be used now. It
//! comes from the live target alone: a refusal, a result or work under way
//! never draws it.
//!
//! The space is owned, in this order, by work in progress (the ring and a
//! line saying what is done), a refusal (its reason, no keycap), a live
//! offer (one action with its keycap, or the action selector) or a result
//! (a line, two seconds at most). [`owner`] resolves that once from what
//! each has to say; the game (`feed`) asks it and writes [`HudAim`], and
//! the parts here are switched on and off by it before the layout runs.
//!
//! All of it hangs off one node that fills the view, so the mark and the
//! group are centred by the layout itself, in the pass that first lays
//! them out. The group sits under the aim point, over it, or (offers
//! only) where it was before U1, as `Settings.interface
//! .interaction_placement` says; a new placement builds the HUD again
//! (`HudLayout`).

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::{
    HUD_Z, HudAnchor, HudLayout, HudPart, HudSystems, rebuild,
    selector::{LINES, Offers, window},
    visibility::{HudGroup, Ink, hud_text},
};
use crate::{
    core::{InteractionPlacement, Settings},
    ui::{
        menus::settings::key_name,
        theme::{UiAssets, color, metric},
    },
};

/// The group's near edge is this far from the aim point.
const CLEAR: f32 = 24.0;
/// Where offers were before U1, right of and below the aim point: one
/// action, and the list.
const LEGACY_SINGLE: Vec2 = Vec2::new(17.0, 14.0);
const LEGACY_LIST: Vec2 = Vec2::new(30.0, 24.0);
const KEYCAP: f32 = 22.0;
const KEYCAP_TEXT: f32 = 13.0;
const KEYCAP_PAD: f32 = 4.0;
const GAP: f32 = 8.0;
/// The selector: its least width, the room above and below its lines, a
/// line's height, the highlight's stroke and the room either side of a
/// line (the stroke is in the left one).
const LIST_MIN_WIDTH: f32 = 132.0;
const LIST_PAD: f32 = 4.0;
const LINE_HEIGHT: f32 = 26.0;
const STROKE: f32 = 2.0;
const LINE_PAD: (f32, f32) = (10.0, 14.0);
/// Fill of the selector, and with high contrast on.
const LIST_FILL: f32 = 0.66;
const LIST_FILL_CONTRAST: f32 = 0.92;
/// The lines whose width the selector keeps room for, so that scrolling
/// a long list does not change its width.
const SIZED: usize = 12;
/// The ring: its marks, its radius and a mark's side. Its centre is
/// `CLEAR + RADIUS + MARK / 2`, 36, from the aim point.
const MARKS: usize = 24;
const RADIUS: f32 = 11.0;
const MARK: f32 = 2.0;
/// The line under the ring starts 56 from the aim point.
const RING_GAP: f32 = 8.0;
/// The backing of a line that stands alone, and its room.
const BACKING: f32 = 0.56;
const BACKING_PAD: Vec2 = Vec2::new(7.0, 3.0);
const DOT: f32 = 2.0;
/// A tick of the cross: its length, and how far from the middle it
/// starts.
const TICK: f32 = 6.0;
const TICK_GAP: f32 = 4.0;

/// What has the space about the aim point.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Owner {
    #[default]
    Nothing,
    /// Something is being done: how far along, where that can be seen
    /// coming, and what it is.
    Work { share: Option<f32>, label: String },
    /// Why the last thing asked for was not done.
    Refusal(String),
    /// What the interact key would do.
    Offer(Offers),
    /// What came of the last thing done.
    Result(String),
}

/// What each of the four has to say this frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Claims {
    pub work: Option<(Option<f32>, String)>,
    pub refusal: Option<String>,
    pub offers: Option<Offers>,
    pub result: Option<String>,
}

/// Who owns the space: work, then a refusal, then a live offer, then a
/// result. With `prompts` off (the Interaction prompts setting) offers
/// are not drawn and so own nothing.
pub fn owner(claims: Claims, prompts: bool) -> Owner {
    if let Some((share, label)) = claims.work {
        return Owner::Work { share, label };
    }
    if let Some(why) = claims.refusal.filter(|why| !why.is_empty()) {
        return Owner::Refusal(why);
    }
    if let Some(offers) = claims
        .offers
        .filter(|offers| prompts && !offers.lines.is_empty())
    {
        return Owner::Offer(offers);
    }
    match claims.result.filter(|said| !said.is_empty()) {
        Some(said) => Owner::Result(said),
        None => Owner::Nothing,
    }
}

/// The aim point as the HUD shows it.
#[derive(Resource, Debug, Clone, PartialEq, Default)]
pub struct HudAim {
    /// The look rests on something that can be used now. The crosshair
    /// is drawn from this and from nothing else.
    pub target: bool,
    pub owner: Owner,
}

impl HudAim {
    /// An offer or the selector is to be drawn.
    pub fn offers(&self) -> bool {
        matches!(self.owner, Owner::Offer(_))
    }

    /// Work, a refusal or a result is to be drawn.
    pub fn says(&self) -> bool {
        matches!(
            self.owner,
            Owner::Work { .. } | Owner::Refusal(_) | Owner::Result(_)
        )
    }
}

/// A piece of the mark at the aim point.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Dot,
    Tick,
}

/// A part of what owns the space.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// One action: its row, its keycap, the key and what it does.
    Single,
    SingleKeycap,
    SingleKey,
    SingleText,
    /// The selector, and for each of its lines the row, the keycap, the
    /// key and what it does.
    List,
    Row(usize),
    Keycap(usize),
    Key(usize),
    Verb(usize),
    /// The rows that are never seen and only keep the selector as wide
    /// as its widest line and key.
    SizedKey(usize),
    SizedVerb(usize),
    /// Work: the ring, each of its marks clockwise from the top, and the
    /// line under it.
    Work,
    Ring,
    RingMark(usize),
    WorkLabel,
    /// A refusal or a result.
    Message,
    MessageText,
}

/// What the aim point shows when the game has nothing for it: set by
/// the debug module to look at the group without a world to use.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct AimExample(pub HudAim);

pub struct AimPlugin;

impl Plugin for AimPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudAim>().add_systems(
            Update,
            (
                spawn.run_if(rebuild).in_set(HudSystems::Build),
                (update, style_mark).in_set(HudSystems::Fill),
            ),
        );
    }
}

/// How many marks of the ring are lit at `progress`.
pub fn lit(progress: f32) -> usize {
    (progress.clamp(0.0, 1.0) * MARKS as f32).round() as usize
}

/// A node whose top-left corner is `offset` from the centre of its
/// parent, which is the view.
fn from_centre(offset: Vec2) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: percent(50),
        top: percent(50),
        margin: UiRect::left(px(offset.x)).with_top(px(offset.y)),
        ..default()
    }
}

/// The outlined box of a key, as wide as the key's name needs.
fn keycap(layout: &HudLayout) -> Node {
    Node {
        min_width: layout.px(KEYCAP),
        height: layout.px(KEYCAP),
        border: UiRect::all(px(metric::HAIRLINE)),
        padding: UiRect::horizontal(layout.px(KEYCAP_PAD)),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        flex_shrink: 0.0,
        ..default()
    }
}

/// A line of the selector.
fn line(layout: &HudLayout) -> Node {
    Node {
        height: layout.px(LINE_HEIGHT),
        border: UiRect::left(layout.px(STROKE)),
        padding: UiRect::left(layout.px(LINE_PAD.0 - STROKE)).with_right(layout.px(LINE_PAD.1)),
        column_gap: layout.px(GAP),
        align_items: AlignItems::Center,
        flex_shrink: 0.0,
        ..default()
    }
}

fn spawn(mut commands: Commands, ui: Res<UiAssets>, layout: Res<HudLayout>) {
    let layout = &*layout;
    // The one parent: the whole view, whose centre is the aim point.
    let anchor = commands
        .spawn((
            HudAnchor,
            GlobalZIndex(HUD_Z),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
                ..default()
            },
        ))
        .id();

    // The mark: a dot, four ticks about it, or both. Each is light
    // inside a dark edge, to hold over sky and ground.
    let group = HudGroup::Crosshair;
    let dot = layout.len(DOT);
    let (long, gap) = (layout.len(TICK), layout.len(TICK_GAP));
    let piece = |part: Mark, size: Vec2, middle: Vec2| {
        (
            HudPart(group),
            part,
            ChildOf(anchor),
            Node {
                width: px(size.x + 2.0),
                height: px(size.y + 2.0),
                border: UiRect::all(px(1)),
                ..from_centre(middle - (size + 2.0) / 2.0)
            },
            Ink::panel(
                group,
                color::HOT.with_alpha(0.9),
                color::VOID.with_alpha(0.55),
            ),
        )
    };
    commands.spawn(piece(Mark::Dot, Vec2::splat(dot), Vec2::ZERO));
    let out = gap + long / 2.0;
    for way in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
        // Along its own way a tick is `long`, across it as thick as the
        // dot.
        let size = way.abs() * long + way.yx().abs() * dot;
        commands.spawn(piece(Mark::Tick, size, way * out));
    }

    // The group: as wide as the view, its children centred in it, its
    // near edge a little off the aim point. It grows away from the point.
    let above = layout.placement == InteractionPlacement::Above;
    let centred = commands
        .spawn((
            ChildOf(anchor),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..if above {
                    Node {
                        bottom: percent(50),
                        margin: UiRect::bottom(layout.px(CLEAR)),
                        ..default()
                    }
                } else {
                    Node {
                        top: percent(50),
                        margin: UiRect::top(layout.px(CLEAR)),
                        ..default()
                    }
                }
            },
        ))
        .id();
    // Offers go in the group, or with Offset where they were before.
    let (single_home, list_home) = if layout.placement == InteractionPlacement::Offset {
        let mut home = |offset: Vec2| {
            commands
                .spawn((
                    ChildOf(anchor),
                    Pickable::IGNORE,
                    from_centre(offset * layout.scale),
                ))
                .id()
        };
        (home(LEGACY_SINGLE), home(LEGACY_LIST))
    } else {
        (centred, centred)
    };

    // One action: a keycap and what it does.
    let group = HudGroup::Prompt;
    let key_font = || ui.semibold(layout.len(KEYCAP_TEXT));
    let action_font = || ui.semibold(layout.len(metric::TEXT_ACTION));
    commands.spawn((
        HudPart(group),
        Part::Single,
        ChildOf(single_home),
        Node {
            column_gap: layout.px(GAP),
            align_items: AlignItems::Center,
            display: Display::None,
            ..default()
        },
        children![
            (
                Part::SingleKeycap,
                keycap(layout),
                Ink::panel(group, layout.fill(), color::HOT.with_alpha(0.85)),
                children![(Part::SingleKey, hud_text(group, "", key_font(), color::HOT),)],
            ),
            (
                Part::SingleText,
                hud_text(group, "", action_font(), color::HOT),
            ),
        ],
    ));

    // The selector.
    let fill = color::VOID.with_alpha(if layout.contrast {
        LIST_FILL_CONTRAST
    } else {
        LIST_FILL
    });
    let list = commands
        .spawn((
            HudPart(group),
            Part::List,
            ChildOf(list_home),
            Node {
                min_width: layout.px(LIST_MIN_WIDTH),
                padding: UiRect::vertical(layout.px(LIST_PAD)),
                border: UiRect::all(px(metric::HAIRLINE)),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
            Ink::panel(group, fill, layout.line()),
        ))
        .id();
    // Rows of no height with every line of the list in them: the panel
    // is as wide as the widest, whichever five show.
    let unseen = |part: Part, font: TextFont| (part, Text::new(""), font, TextColor(Color::NONE));
    for slot in 0..SIZED {
        commands.spawn((
            ChildOf(list),
            Node {
                height: px(0),
                min_height: px(0),
                max_height: px(0),
                overflow: Overflow::clip(),
                ..line(layout)
            },
            children![
                (
                    keycap(layout),
                    children![unseen(Part::SizedKey(slot), key_font())],
                ),
                unseen(Part::SizedVerb(slot), action_font()),
            ],
        ));
    }
    for slot in 0..LINES {
        commands.spawn((
            Part::Row(slot),
            ChildOf(list),
            line(layout),
            Ink::panel(group, Color::NONE, Color::NONE),
            children![
                (
                    Part::Keycap(slot),
                    keycap(layout),
                    Ink::panel(group, Color::NONE, Color::NONE),
                    children![(Part::Key(slot), hud_text(group, "", key_font(), color::HOT))],
                ),
                (
                    Part::Verb(slot),
                    hud_text(group, "", action_font(), color::HOT),
                ),
            ],
        ));
    }

    // Work: the ring nearest the aim point, the line beyond it.
    let group = HudGroup::Use;
    let backing = || {
        (
            Node {
                padding: UiRect::axes(layout.px(BACKING_PAD.x), layout.px(BACKING_PAD.y)),
                ..default()
            },
            Ink::new(group, color::VOID.with_alpha(BACKING)),
        )
    };
    let work = commands
        .spawn((
            HudPart(group),
            Part::Work,
            ChildOf(centred),
            Node {
                flex_direction: if above {
                    FlexDirection::ColumnReverse
                } else {
                    FlexDirection::Column
                },
                align_items: AlignItems::Center,
                row_gap: layout.px(RING_GAP),
                display: Display::None,
                ..default()
            },
        ))
        .id();
    let side = layout.len(2.0 * RADIUS + MARK);
    let ring = commands
        .spawn((
            Part::Ring,
            ChildOf(work),
            Node {
                width: px(side),
                height: px(side),
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .id();
    let (size, radius) = (layout.len(MARK), layout.len(RADIUS));
    for index in 0..MARKS {
        let angle = index as f32 / MARKS as f32 * TAU;
        let at = Vec2::splat(side / 2.0) + Vec2::new(angle.sin(), -angle.cos()) * radius
            - Vec2::splat(size / 2.0);
        commands.spawn((
            Part::RingMark(index),
            ChildOf(ring),
            Node {
                position_type: PositionType::Absolute,
                left: px(at.x),
                top: px(at.y),
                width: px(size),
                height: px(size),
                ..default()
            },
            Ink::new(group, Color::NONE),
        ));
    }
    commands.spawn((
        ChildOf(work),
        backing(),
        children![(
            Part::WorkLabel,
            hud_text(group, "", action_font(), color::HOT),
        )],
    ));

    // A refusal or a result: one line.
    commands.spawn((
        HudPart(group),
        Part::Message,
        ChildOf(centred),
        Node {
            display: Display::None,
            ..backing().0
        },
        backing().1,
        children![(
            Part::MessageText,
            hud_text(group, "", action_font(), color::HOT),
        )],
    ));
}

/// Shows the pieces of the style the settings choose.
fn style_mark(settings: Res<Settings>, mut pieces: Query<(&Mark, &mut Node)>) {
    let style = settings.interface.aim_mark;
    for (piece, mut node) in &mut pieces {
        let shown = match piece {
            Mark::Dot => style.dot(),
            Mark::Tick => style.cross(),
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

type Parts<'a> = (
    &'a Part,
    Option<&'a mut Node>,
    Option<&'a mut Text>,
    Option<&'a mut Ink>,
);

/// Switches on what owns the space and writes it; everything else is
/// taken out of the layout.
fn update(aim: Res<HudAim>, layout: Res<HudLayout>, mut parts: Query<Parts>) {
    let offers = match &aim.owner {
        Owner::Offer(offers) => Some(offers),
        _ => None,
    };
    let single = offers.filter(|offers| !offers.choice());
    let list = offers.filter(|offers| offers.choice());
    let work = match &aim.owner {
        Owner::Work { share, label } => Some((share.map(lit), label.as_str())),
        _ => None,
    };
    let message = match &aim.owner {
        Owner::Refusal(text) => Some((text.as_str(), color::HOT)),
        Owner::Result(text) => Some((text.as_str(), color::BONE)),
        _ => None,
    };
    let key = offers.map(|offers| key_name(offers.key));
    let first = list.map_or(0, |list| window(list.highlight, list.lines.len()));
    // A line that cannot be done is quieter than those that can.
    let quiet = color::STEEL;
    let usable = if layout.contrast {
        color::HOT
    } else {
        color::BONE
    };

    for (part, node, text, ink) in &mut parts {
        let mut shown: Option<bool> = None;
        let mut says: Option<String> = None;
        // (colour, edge)
        let mut tint: Option<(Color, Color)> = None;
        match *part {
            Part::Single => shown = Some(single.is_some()),
            Part::List => shown = Some(list.is_some()),
            Part::Work => shown = Some(work.is_some()),
            Part::Ring => shown = Some(work.is_some_and(|(lit, _)| lit.is_some())),
            Part::Message => shown = Some(message.is_some()),
            Part::SingleKeycap => {}
            Part::SingleKey => says = single.and(key.clone()),
            Part::SingleText => {
                if let Some(line) = single.and_then(|single| single.lines.first()) {
                    says = Some(line.written());
                    let colour = if line.blocked.is_some() {
                        quiet
                    } else {
                        color::HOT
                    };
                    tint = Some((colour, Color::NONE));
                }
            }
            Part::SizedKey(slot) | Part::SizedVerb(slot) => {
                if let Some(list) = list {
                    let line = list.lines.get(slot);
                    says = Some(match (part, line) {
                        (Part::SizedKey(_), Some(_)) => key.clone().unwrap_or_default(),
                        (_, Some(line)) => line.written(),
                        (_, None) => String::new(),
                    });
                }
            }
            Part::Row(slot) | Part::Keycap(slot) | Part::Key(slot) | Part::Verb(slot) => {
                let Some(list) = list else {
                    continue;
                };
                let at = first + slot;
                let line = list.lines.get(at);
                let active = line.is_some() && at == list.highlight;
                match part {
                    Part::Row(_) => {
                        shown = Some(line.is_some());
                        tint = Some((
                            if active && layout.contrast {
                                color::GUNMETAL_700
                            } else {
                                Color::NONE
                            },
                            if active { color::AMBER } else { Color::NONE },
                        ));
                    }
                    // Every line keeps the key's width; only the
                    // highlighted one shows it.
                    Part::Keycap(_) => {
                        tint = Some((
                            Color::NONE,
                            if active {
                                color::HOT.with_alpha(0.85)
                            } else {
                                Color::NONE
                            },
                        ));
                    }
                    Part::Key(_) => {
                        says = key.clone();
                        tint = Some((if active { color::HOT } else { Color::NONE }, Color::NONE));
                    }
                    _ => {
                        says = Some(line.map(|line| line.written()).unwrap_or_default());
                        let colour = match line {
                            Some(line) if line.blocked.is_some() => quiet,
                            _ if active => color::HOT,
                            _ => usable,
                        };
                        tint = Some((colour, Color::NONE));
                    }
                }
            }
            Part::RingMark(index) => {
                let colour = match work.and_then(|(lit, _)| lit) {
                    Some(lit) if index < lit => color::HOT,
                    Some(_) => color::STEEL.with_alpha(layout.dim()),
                    None => Color::NONE,
                };
                tint = Some((colour, Color::NONE));
            }
            Part::WorkLabel => says = work.map(|(_, label)| label.to_owned()),
            Part::MessageText => {
                if let Some((said, colour)) = message {
                    says = Some(said.to_owned());
                    tint = Some((colour, Color::NONE));
                }
            }
        }
        if let (Some(shown), Some(mut node)) = (shown, node) {
            let display = if shown { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
        }
        if let (Some(says), Some(mut text)) = (says, text)
            && text.0 != says
        {
            text.0 = says;
        }
        if let (Some((colour, edge)), Some(mut ink)) = (tint, ink)
            && (ink.color != colour || ink.edge != edge)
        {
            ink.color = colour;
            ink.edge = edge;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::selector::Line, *};

    fn offers(lines: &[&str]) -> Offers {
        Offers {
            key: KeyCode::KeyF,
            lines: lines.iter().map(|line| Line::new(*line)).collect(),
            highlight: 0,
        }
    }

    fn all() -> Claims {
        Claims {
            work: Some((Some(0.5), "Fitting battery".to_owned())),
            refusal: Some("Needs a wrench set".to_owned()),
            offers: Some(offers(&["Open", "Get in"])),
            result: Some("Battery fitted".to_owned()),
        }
    }

    /// Work, then a refusal, then a live offer, then a result: whatever
    /// else has something to say, one of them owns the space.
    #[test]
    fn the_space_has_one_owner_in_the_guides_order() {
        let mut claims = all();
        assert!(matches!(owner(claims.clone(), true), Owner::Work { .. }));
        claims.work = None;
        assert_eq!(
            owner(claims.clone(), true),
            Owner::Refusal("Needs a wrench set".to_owned())
        );
        claims.refusal = None;
        assert_eq!(
            owner(claims.clone(), true),
            Owner::Offer(offers(&["Open", "Get in"]))
        );
        claims.offers = None;
        assert_eq!(
            owner(claims.clone(), true),
            Owner::Result("Battery fitted".to_owned())
        );
        claims.result = None;
        assert_eq!(owner(claims, true), Owner::Nothing);
    }

    /// With prompts off an offer is not drawn, so it holds nothing back:
    /// work, a refusal and a result are still said.
    #[test]
    fn hidden_offers_own_nothing() {
        let mut claims = all();
        assert!(matches!(owner(claims.clone(), false), Owner::Work { .. }));
        claims.work = None;
        claims.refusal = None;
        assert_eq!(
            owner(claims.clone(), false),
            Owner::Result("Battery fitted".to_owned())
        );
        claims.result = None;
        assert_eq!(owner(claims, false), Owner::Nothing);
    }

    /// No owner draws two of keycap, ring and result: an offer is the
    /// only one with a keycap, work the only one with a ring.
    #[test]
    fn keycap_ring_and_result_never_meet() {
        for prompts in [true, false] {
            for mask in 0..16 {
                let full = all();
                let claims = Claims {
                    work: full.work.filter(|_| mask & 1 != 0),
                    refusal: full.refusal.filter(|_| mask & 2 != 0),
                    offers: full.offers.filter(|_| mask & 4 != 0),
                    result: full.result.filter(|_| mask & 8 != 0),
                };
                let aim = HudAim {
                    target: true,
                    owner: owner(claims, prompts),
                };
                let (keycap, ring, line) = (
                    aim.offers(),
                    matches!(aim.owner, Owner::Work { .. }),
                    matches!(aim.owner, Owner::Refusal(_) | Owner::Result(_)),
                );
                assert!(
                    u8::from(keycap) + u8::from(ring) + u8::from(line) <= 1,
                    "{mask}"
                );
                assert_eq!(aim.says(), ring || line);
            }
        }
    }

    /// An empty refusal or result is nothing to show.
    #[test]
    fn nothing_said_owns_nothing() {
        let claims = Claims {
            refusal: Some(String::new()),
            result: Some(String::new()),
            ..default()
        };
        assert_eq!(owner(claims, true), Owner::Nothing);
    }

    #[test]
    fn the_ring_fills_with_the_work() {
        assert_eq!(lit(0.0), 0);
        assert_eq!(lit(0.5), MARKS / 2);
        assert_eq!(lit(1.0), MARKS);
        assert_eq!(lit(7.0), MARKS);
    }

    /// The guide's numbers: the group's edge 24 from the aim point, the
    /// ring's centre 36 and the line under it 56.
    #[test]
    fn the_group_keeps_the_guides_distances() {
        let ring = 2.0 * RADIUS + MARK;
        assert_eq!(CLEAR, 24.0);
        assert_eq!(CLEAR + ring / 2.0, 36.0);
        assert_eq!(CLEAR + ring + RING_GAP, 56.0);
        assert_eq!(
            (LEGACY_SINGLE, LEGACY_LIST),
            (Vec2::new(17.0, 14.0), Vec2::new(30.0, 24.0))
        );
    }
}
