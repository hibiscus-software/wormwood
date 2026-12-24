/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Driving (handoff V5): the shifter overlay, at the bottom right just
//! left of where the weapon panel is (Cody, during V5; the handoff had
//! it centred low), and the driving readout, centred low.
//!
//! The overlay shows while the shifter key is held: the gear lever's
//! gate as lines with the knob on it, the gear that is in, large, and
//! beside it in amber the gear asked for while that is another one, the
//! engine's speed as a bar with the limit marked, and the marks of the
//! transfer case with their keys. Above it, when the drivetrain gave a
//! reason for refusing, that reason. It is under a fifth of the screen's
//! height, and its place is fixed by where the weapon panel would be,
//! shown or not.
//!
//! The readout is a strip with the speed, the gear and the tell-tales
//! (lights, handbrake, front axle, low range), each in a field of a
//! fixed width so that nothing moves as a value changes. It shows in the
//! view from outside only; from the seat the dashboard says it all. The
//! two never show together.
//!
//! Lines are nodes a pixel wide, text is live and upper case, and only
//! the limit's mark is coloured (`HUD_STYLE.md`). The game writes
//! [`HudDrive`] (`feed`).

use bevy::prelude::*;

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    visibility::{HudGroup, Ink, hud_text},
    weapon,
};
use crate::ui::{
    menus::settings::key_name,
    theme::{UiAssets, color, metric},
};

/// The most slots a gate is drawn with.
const SLOTS: usize = 6;
/// The gate's drawing: its size, and the room round it for the figures.
const GATE: Vec2 = Vec2::new(120.0, 96.0);
const GATE_PAD: f32 = 20.0;
const KNOB: f32 = 9.0;
/// The engine speed's bar.
const BAR: Vec2 = Vec2::new(8.0, 120.0);
/// The whole overlay: under a fifth of the 1080 canvas.
const PANEL: Vec2 = Vec2::new(326.0, 168.0);
const PANEL_HEIGHT: f32 = PANEL.y;
/// The reason above the overlay: its gap, its type and its backing.
const REASON_GAP: f32 = 8.0;
const REASON_TEXT: f32 = 15.0;
const REASON_BACKING: f32 = 0.67;
/// The gear that is in, and the one asked for beside it.
const GEAR_TEXT: f32 = 34.0;
const REQUEST_TEXT: f32 = 13.0;
/// A key of the transfer case, as the interaction prompt's.
const KEYCAP: f32 = 22.0;
/// The readout: its height, the room at its ends and between its
/// fields.
const STRIP_HEIGHT: f32 = 38.0;
const STRIP_INSET: f32 = 12.0;
const STRIP_GAP: f32 = 14.0;
/// The fields of the readout: three digits of speed, the gear, and the
/// four tell-tales (lights or main beam, handbrake, front axle, low
/// range). English; a longer language needs wider ones.
const SPEED_FIELD: f32 = 40.0;
const GEAR_FIELD: f32 = 24.0;
const TELL_FIELDS: [f32; 4] = [50.0, 72.0, 32.0, 38.0];
/// The unit sits this close after the speed.
const UNIT_GAP: f32 = 5.0;
const STRIP_FIGURE: f32 = 22.0;
const STRIP_UNIT: f32 = 12.0;
const STRIP_TELL: f32 = 13.0;
/// How far above the bottom of the screen both sit.
const BOTTOM: f32 = 64.0;
/// The gap between the overlay and the weapon panel.
const BESIDE_WEAPON: f32 = 16.0;

/// A slot of the gate as it is drawn: its figure, and where its end is
/// (x to the right, y up, each -1 to 1 of the gate's box).
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub label: &'static str,
    pub end: Vec2,
}

/// The shifter overlay's contents.
#[derive(Debug, Clone, PartialEq)]
pub struct Shifter {
    pub slots: Vec<Slot>,
    /// The channel's ends, x of the gate's box, and its height.
    pub channel: (f32, f32),
    pub neutral: f32,
    /// The knob, in the gate's box.
    pub knob: Vec2,
    /// The figure of the gear that is in, and of the one the lever is
    /// held in.
    pub engaged: &'static str,
    pub asked: &'static str,
    /// The engine's speed and its limit, as shares of the bar.
    pub rpm: f32,
    pub limit: f32,
    pub four_wheel_drive: bool,
    pub low_range: bool,
    pub front_key: KeyCode,
    pub range_key: KeyCode,
    /// Why the lever or a transfer lever was refused.
    pub refusal: Option<String>,
}

/// The driving readout's contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Strip {
    pub kmh: u32,
    pub gear: &'static str,
    /// 0 out, 1 dim, 2 bright.
    pub lights: u8,
    pub handbrake: bool,
    pub four_wheel_drive: bool,
    pub low_range: bool,
}

/// What the HUD shows of the vehicle being driven.
#[derive(Resource, Debug, Clone, PartialEq, Default)]
pub struct HudDrive {
    pub shifter: Option<Shifter>,
    pub strip: Option<Strip>,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Overlay,
    Strip,
    Channel,
    /// A slot's line and its figure.
    Line(usize),
    Figure(usize),
    Knob,
    Rpm,
    Limit,
    Gear,
    /// The gear asked for, while it is not the one that is in.
    Request,
    /// The reason's backing and its words.
    Reason,
    Front,
    FrontKey,
    Range,
    RangeKey,
    Refusal,
    Speed,
    StripGear,
    /// The strip's tell-tales: lights, handbrake, front axle, low range.
    Tell(usize),
}

pub struct DrivePlugin;

impl Plugin for DrivePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudDrive>().add_systems(
            Update,
            (
                spawn.run_if(rebuild).in_set(HudSystems::Build),
                update.in_set(HudSystems::Fill),
            ),
        );
    }
}

fn spawn(mut commands: Commands, ui: Res<UiAssets>, layout: Res<HudLayout>) {
    let group = HudGroup::Drive;
    let line = || Ink::new(group, layout.line());
    let caption = |part: Part, text: &'static str, colour: Color| {
        (
            part,
            hud_text(
                group,
                text,
                ui.semibold(layout.len(metric::TEXT_CAPTION)),
                colour,
            ),
        )
    };
    let root = commands
        .spawn((
            HudRoot(group),
            GlobalZIndex(HUD_Z),
            Node {
                position_type: PositionType::Absolute,
                // Its right edge a gap from the weapon panel's left one,
                // its bottom on the same line.
                right: px(metric::HUD_MARGIN_X + layout.len(weapon::WIDTH + BESIDE_WEAPON)),
                bottom: px(metric::HUD_MARGIN_Y),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::End,
                row_gap: layout.px(REASON_GAP),
                ..default()
            },
        ))
        .id();
    commands.spawn((
        Part::Reason,
        ChildOf(root),
        Node {
            padding: UiRect::axes(layout.px(8.0), layout.px(3.0)),
            display: Display::None,
            ..default()
        },
        Ink::new(group, color::VOID.with_alpha(REASON_BACKING)),
        children![(
            Part::Refusal,
            hud_text(group, "", ui.semibold(layout.len(REASON_TEXT)), color::HOT),
        )],
    ));

    // The overlay: the gate, the bar, the marks.
    let overlay = commands
        .spawn((
            Part::Overlay,
            ChildOf(root),
            Node {
                width: layout.px(PANEL.x),
                height: layout.px(PANEL_HEIGHT),
                padding: UiRect::axes(layout.px(14.0), layout.px(10.0)),
                column_gap: layout.px(16.0),
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            Ink::new(group, layout.fill()),
        ))
        .id();
    let gate = commands
        .spawn((
            ChildOf(overlay),
            Node {
                width: layout.px(GATE.x + 2.0 * GATE_PAD),
                height: layout.px(GATE.y + 2.0 * GATE_PAD),
                ..default()
            },
        ))
        .id();
    let absolute = || Node {
        position_type: PositionType::Absolute,
        ..default()
    };
    commands.spawn((Part::Channel, ChildOf(gate), absolute(), line()));
    for slot in 0..SLOTS {
        commands.spawn((Part::Line(slot), ChildOf(gate), absolute(), line()));
        commands.spawn((
            ChildOf(gate),
            Node {
                position_type: PositionType::Absolute,
                width: layout.px(GATE_PAD),
                height: layout.px(GATE_PAD),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            children![caption(Part::Figure(slot), "", color::BONE)],
        ));
    }
    commands.spawn((
        Part::Knob,
        ChildOf(gate),
        Node {
            position_type: PositionType::Absolute,
            width: layout.px(KNOB),
            height: layout.px(KNOB),
            ..default()
        },
        Ink::new(group, color::HOT),
    ));
    // The engine's speed: a bar that fills from the bottom, the limit a
    // tick across it.
    commands.spawn((
        ChildOf(overlay),
        Node {
            width: layout.px(BAR.x),
            height: layout.px(BAR.y),
            border: UiRect::all(px(metric::HAIRLINE)),
            flex_direction: FlexDirection::ColumnReverse,
            ..default()
        },
        Ink::edge(group, layout.line()),
        children![
            (
                Part::Rpm,
                Node {
                    width: percent(100),
                    height: percent(0),
                    ..default()
                },
                Ink::new(group, color::BONE),
            ),
            (
                Part::Limit,
                Node {
                    position_type: PositionType::Absolute,
                    left: layout.px(-3.0),
                    right: layout.px(-3.0),
                    height: px(metric::HAIRLINE),
                    ..default()
                },
                Ink::new(group, color::RED),
            ),
        ],
    ));
    // The gear that is in, and the transfer case's marks with their
    // keys.
    let keycap = |part: Part| {
        (
            Node {
                min_width: layout.px(KEYCAP),
                height: layout.px(KEYCAP),
                border: UiRect::all(px(metric::HAIRLINE)),
                padding: UiRect::horizontal(layout.px(4.0)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            Ink::edge(group, color::HOT.with_alpha(0.85)),
            children![(
                part,
                hud_text(group, "", ui.semibold(layout.len(13.0)), color::HOT),
            )],
        )
    };
    let mark = |label: Part, key: Part, text: &'static str| {
        (
            Node {
                column_gap: layout.px(8.0),
                align_items: AlignItems::Center,
                ..default()
            },
            children![keycap(key), caption(label, text, color::BONE)],
        )
    };
    commands.spawn((
        ChildOf(overlay),
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: layout.px(8.0),
            flex_grow: 1.0,
            ..default()
        },
        children![
            (
                Node {
                    column_gap: layout.px(9.0),
                    align_items: AlignItems::Baseline,
                    ..default()
                },
                children![
                    (
                        Part::Gear,
                        hud_text(group, "N", ui.semibold(layout.len(GEAR_TEXT)), color::HOT),
                    ),
                    (
                        Part::Request,
                        hud_text(group, "", ui.semibold(layout.len(REQUEST_TEXT)), color::LOW),
                    ),
                ],
            ),
            mark(Part::Front, Part::FrontKey, "4WD"),
            mark(Part::Range, Part::RangeKey, "LOW"),
        ],
    ));

    // The readout.
    let root = commands
        .spawn((
            HudRoot(group),
            GlobalZIndex(HUD_Z),
            Node {
                position_type: PositionType::Absolute,
                left: percent(0),
                right: percent(0),
                bottom: layout.px(BOTTOM),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .id();
    // Every value sits in a field of its own width, so the strip is as
    // wide at 9 km/h as at 100 and with LIGHTS as with MAIN.
    let field = |width: f32, justify: JustifyContent| Node {
        width: layout.px(width),
        height: percent(100),
        flex_shrink: 0.0,
        align_items: AlignItems::Center,
        justify_content: justify,
        ..default()
    };
    let figure = |part: Part, text: &'static str| {
        (
            part,
            hud_text(
                group,
                text,
                ui.semibold(layout.len(STRIP_FIGURE)),
                color::HOT,
            ),
        )
    };
    let tell = |index: usize| {
        (
            field(TELL_FIELDS[index], JustifyContent::Center),
            children![(
                Part::Tell(index),
                hud_text(
                    group,
                    TELLS[index],
                    ui.semibold(layout.len(STRIP_TELL)),
                    color::BONE
                ),
            )],
        )
    };
    commands.spawn((
        Part::Strip,
        ChildOf(root),
        Node {
            height: layout.px(STRIP_HEIGHT),
            column_gap: layout.px(STRIP_GAP),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(layout.px(STRIP_INSET)),
            display: Display::None,
            ..default()
        },
        Ink::new(group, layout.fill()),
        children![
            (
                Node {
                    column_gap: layout.px(UNIT_GAP),
                    align_items: AlignItems::Center,
                    height: percent(100),
                    ..default()
                },
                children![
                    (
                        field(SPEED_FIELD, JustifyContent::FlexEnd),
                        children![figure(Part::Speed, "0")],
                    ),
                    hud_text(
                        group,
                        "KM/H",
                        ui.semibold(layout.len(STRIP_UNIT)),
                        color::BONE
                    ),
                ],
            ),
            (
                field(GEAR_FIELD, JustifyContent::Center),
                children![figure(Part::StripGear, "N")],
            ),
            tell(0),
            tell(1),
            tell(2),
            tell(3),
        ],
    ));
}

/// The tell-tales' words: the lights' while they are dipped or out.
const TELLS: [&str; 4] = ["LIGHTS", "HANDBRAKE", "4WD", "LOW"];
/// The lights' word on main beam.
const MAIN_BEAM: &str = "MAIN";

/// What a tell-tale says and whether it is lit.
fn tell_tale(strip: &Strip, tell: usize) -> (&'static str, bool) {
    match tell {
        0 if strip.lights == 2 => (MAIN_BEAM, true),
        0 => (TELLS[0], strip.lights > 0),
        1 => (TELLS[1], strip.handbrake),
        2 => (TELLS[2], strip.four_wheel_drive),
        _ => (TELLS[3], strip.low_range),
    }
}

/// What stands beside the gear that is in: the gear the lever asks for,
/// while that is another one.
fn request(shifter: &Shifter) -> String {
    if shifter.asked == shifter.engaged {
        String::new()
    } else {
        format!("REQ {}", shifter.asked)
    }
}

/// A point of the gate's box (-1 to 1 each way, y up) in the gate's
/// drawing, from its top left.
fn place(at: Vec2) -> Vec2 {
    Vec2::new(
        GATE_PAD + (at.x + 1.0) * 0.5 * GATE.x,
        GATE_PAD + (1.0 - at.y) * 0.5 * GATE.y,
    )
}

type Parts<'a> = (
    &'a Part,
    Option<&'a mut Node>,
    Option<&'a mut Text>,
    Option<&'a mut Ink>,
    Option<&'a ChildOf>,
);

fn update(
    drive: Res<HudDrive>,
    layout: Res<HudLayout>,
    mut parts: Query<Parts>,
    mut holders: Query<&mut Node, Without<Part>>,
) {
    let dim = color::BONE.with_alpha(layout.dim());
    let lit = |on: bool| if on { color::HOT } else { dim };
    // What is off in the readout stays readable.
    let quiet = if layout.contrast {
        color::BONE
    } else {
        color::STEEL
    };
    for (part, node, text, ink, parent) in &mut parts {
        let mut node = node;
        let mut show = |shown: bool| {
            let display = if shown { Display::Flex } else { Display::None };
            if let Some(node) = node.as_mut()
                && node.display != display
            {
                node.display = display;
            }
        };
        let mut says: Option<(String, Color)> = None;
        let mut tint: Option<Color> = None;
        // (left, top, width, height) of an absolute node, logical px.
        let mut rect: Option<(f32, f32, f32, f32)> = None;
        match (*part, &drive.shifter, &drive.strip) {
            (Part::Overlay, shifter, _) => show(shifter.is_some()),
            (Part::Strip, shifter, strip) => show(shifter.is_none() && strip.is_some()),
            // Only what the drivetrain gave as its reason is said, as
            // it gave it.
            (Part::Reason, shifter, _) => show(
                shifter
                    .as_ref()
                    .is_some_and(|shifter| shifter.refusal.is_some()),
            ),
            (Part::Refusal, shifter, _) => {
                let text = shifter
                    .as_ref()
                    .and_then(|shifter| shifter.refusal.as_deref())
                    .unwrap_or_default();
                says = Some((text.to_owned(), color::HOT));
            }
            (Part::Channel, Some(shifter), _) => {
                let (from, to) = (
                    place(Vec2::new(shifter.channel.0, shifter.neutral)),
                    place(Vec2::new(shifter.channel.1, shifter.neutral)),
                );
                rect = Some((from.x, from.y, to.x - from.x + 1.0, 1.0));
            }
            (Part::Line(slot), Some(shifter), _) => match shifter.slots.get(slot) {
                Some(slot) => {
                    let (end, mouth) = (
                        place(slot.end),
                        place(Vec2::new(slot.end.x, shifter.neutral)),
                    );
                    let top = end.y.min(mouth.y);
                    rect = Some((end.x, top, 1.0, (end.y - mouth.y).abs() + 1.0));
                }
                None => rect = Some((0.0, 0.0, 0.0, 0.0)),
            },
            (Part::Figure(slot), Some(shifter), _) => {
                let found = shifter.slots.get(slot);
                let label = found.map_or("", |slot| slot.label);
                says = Some((
                    label.to_owned(),
                    lit(found.is_some() && label == shifter.engaged),
                ));
                // The figure's box sits beyond the slot's end.
                if let (Some(slot), Some(parent)) = (found, parent)
                    && let Ok(mut holder) = holders.get_mut(parent.parent())
                {
                    let end = place(slot.end);
                    let beyond = if slot.end.y > shifter.neutral {
                        -GATE_PAD
                    } else {
                        0.0
                    };
                    let (left, top) =
                        (layout.px(end.x - 0.5 * GATE_PAD), layout.px(end.y + beyond));
                    if holder.left != left || holder.top != top {
                        holder.left = left;
                        holder.top = top;
                    }
                }
            }
            (Part::Knob, Some(shifter), _) => {
                let at = place(shifter.knob);
                rect = Some((at.x - 0.5 * KNOB + 0.5, at.y - 0.5 * KNOB + 0.5, KNOB, KNOB));
            }
            (Part::Rpm, Some(shifter), _) => {
                let height = percent(100.0 * shifter.rpm.clamp(0.0, 1.0));
                if let Some(node) = node.as_mut()
                    && node.height != height
                {
                    node.height = height;
                }
                tint = Some(if shifter.rpm >= shifter.limit {
                    color::AMBER
                } else {
                    color::BONE
                });
            }
            (Part::Limit, Some(shifter), _) => {
                let bottom = percent(100.0 * shifter.limit.clamp(0.0, 1.0));
                if let Some(node) = node.as_mut()
                    && node.bottom != bottom
                {
                    node.bottom = bottom;
                }
            }
            // The gear that is in is always the large figure, N and R
            // too; a gear the lever asks for that has not gone in stands
            // beside it and never in its place.
            (Part::Gear, Some(shifter), _) => {
                says = Some((shifter.engaged.to_owned(), color::HOT));
            }
            (Part::Request, Some(shifter), _) => {
                says = Some((request(shifter), color::LOW));
            }
            (Part::Front, Some(shifter), _) => {
                says = Some(("4WD".to_owned(), lit(shifter.four_wheel_drive)));
            }
            (Part::Range, Some(shifter), _) => {
                says = Some((
                    if shifter.low_range { "LOW" } else { "HIGH" }.to_owned(),
                    lit(shifter.low_range),
                ));
            }
            (Part::FrontKey, Some(shifter), _) => {
                says = Some((key_name(shifter.front_key), color::HOT));
            }
            (Part::RangeKey, Some(shifter), _) => {
                says = Some((key_name(shifter.range_key), color::HOT));
            }
            (Part::Speed, _, Some(strip)) => says = Some((strip.kmh.to_string(), color::HOT)),
            (Part::StripGear, _, Some(strip)) => says = Some((strip.gear.to_owned(), color::HOT)),
            (Part::Tell(tell), _, Some(strip)) => {
                let (label, on) = tell_tale(strip, tell);
                says = Some((label.to_owned(), if on { color::HOT } else { quiet }));
            }
            _ => {}
        }
        if let (Some((left, top, width, height)), Some(node)) = (rect, node.as_mut()) {
            // A line stays one pixel wide whatever the HUD's scale.
            let side = |length: f32| {
                if length == 1.0 {
                    px(metric::HAIRLINE)
                } else {
                    layout.px(length)
                }
            };
            let wanted = (layout.px(left), layout.px(top), side(width), side(height));
            if (node.left, node.top, node.width, node.height) != wanted {
                (node.left, node.top, node.width, node.height) = wanted;
            }
        }
        if let (Some((value, colour)), Some(mut text)) = (says, text) {
            if text.0 != value {
                text.0 = value;
            }
            tint = Some(colour);
        }
        if let (Some(colour), Some(mut ink)) = (tint, ink)
            && ink.color != colour
        {
            ink.color = colour;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The overlay with its refusal line is under a fifth of the screen.
    #[test]
    fn the_overlay_is_under_a_fifth_of_the_screen() {
        assert!(PANEL_HEIGHT + REASON_GAP + 26.0 <= 1080.0 / 5.0);
        assert!(GATE.y + 2.0 * GATE_PAD <= PANEL_HEIGHT - 20.0);
        assert!(BAR.y <= PANEL_HEIGHT - 20.0);
    }

    fn shifter(engaged: &'static str, asked: &'static str) -> Shifter {
        Shifter {
            slots: Vec::new(),
            channel: (-1.0, 1.0),
            neutral: 0.0,
            knob: Vec2::ZERO,
            engaged,
            asked,
            rpm: 0.3,
            limit: 0.9,
            four_wheel_drive: false,
            low_range: false,
            front_key: KeyCode::KeyG,
            range_key: KeyCode::KeyT,
            refusal: None,
        }
    }

    /// The gear asked for stands beside the gear that is in only while
    /// the two differ; a third refused from neutral leaves N in and
    /// REQ 3 beside it.
    #[test]
    fn a_request_is_said_apart_from_the_gear_that_is_in() {
        assert_eq!(request(&shifter("3", "3")), "");
        assert_eq!(request(&shifter("N", "N")), "");
        assert_eq!(request(&shifter("N", "3")), "REQ 3");
        assert_eq!(request(&shifter("2", "R")), "REQ R");
    }

    /// The readout's fields are the guide's, and the words that change
    /// in them are no wider than the widest that was measured for.
    #[test]
    fn the_readout_keeps_its_fields() {
        assert_eq!((SPEED_FIELD, GEAR_FIELD), (40.0, 24.0));
        assert_eq!(TELL_FIELDS, [50.0, 72.0, 32.0, 38.0]);
        assert_eq!((STRIP_HEIGHT, STRIP_INSET, STRIP_GAP), (38.0, 12.0, 14.0));
        let strip = |lights| Strip {
            kmh: 99,
            gear: "3",
            lights,
            handbrake: true,
            four_wheel_drive: false,
            low_range: false,
        };
        assert_eq!(tell_tale(&strip(0), 0), ("LIGHTS", false));
        assert_eq!(tell_tale(&strip(1), 0), ("LIGHTS", true));
        assert_eq!(tell_tale(&strip(2), 0), ("MAIN", true));
        // The parking brake's word, not the pedal's.
        assert_eq!(tell_tale(&strip(0), 1), ("HANDBRAKE", true));
        assert_eq!(tell_tale(&strip(0), 2), ("4WD", false));
        assert_eq!(tell_tale(&strip(0), 3), ("LOW", false));
    }

    /// The overlay is the guide's size and sits a gap left of the
    /// weapon panel's place: 274 from the right edge at 100%.
    #[test]
    fn the_overlay_sits_beside_the_weapon_panels_place() {
        assert_eq!(PANEL, Vec2::new(326.0, 168.0));
        assert_eq!(metric::HUD_MARGIN_X + weapon::WIDTH + BESIDE_WEAPON, 274.0);
        assert_eq!(metric::HUD_MARGIN_Y, 25.0);
        // The gate, the bar and the gear's column fit across it.
        let inside = PANEL.x - 2.0 * 14.0 - 2.0 * 16.0;
        assert!(GATE.x + 2.0 * GATE_PAD + BAR.x < inside);
    }

    #[test]
    fn the_gates_box_maps_to_its_drawing() {
        assert_eq!(place(Vec2::new(-1.0, 1.0)), Vec2::splat(GATE_PAD));
        assert_eq!(
            place(Vec2::new(1.0, -1.0)),
            Vec2::new(GATE_PAD + GATE.x, GATE_PAD + GATE.y)
        );
    }
}
