/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the two loading screens are made of: the boot field (near-black,
//! the badge, one label, a moving line) and the world screen (the
//! treeline, the badge, the stage and the percentage over a thin track,
//! one hint). Placed by `menus::place` on the guide's drawing.

use bevy::{camera::ClearColorConfig, prelude::*};

use crate::ui::{
    menus::{
        layout::{
            BOOT_EMBLEM, BOOT_LABEL, BOOT_SEGMENT, BOOT_TEXT, BOOT_TRACK, HINT_KEYCAP_TEXT,
            HINT_TEXT, LANDSCAPE, PERCENT_TEXT, STAGE_TEXT, TITLE, WORLD_EMBLEM, WORLD_HINT,
            WORLD_STATUS, WORLD_TRACK,
        },
        place::{Covers, Fitted, FittedText, fitted_node},
    },
    theme::{UiAssets, color},
};

/// Over every other part of the UI.
const Z: i32 = 1_000;
/// Drawn after every other camera.
const CAMERA_ORDER: isize = 10;
/// Seconds the moving segment takes from one end of its track to the
/// other.
const SWEEP_SECONDS: f32 = 1.4;

/// The pictures of the loading screens. Loaded as the plugin is built,
/// ahead of everything the world asks for.
#[derive(Resource)]
pub(super) struct Art {
    pub badge: Handle<Image>,
    pub landscape: Handle<Image>,
}

impl FromWorld for Art {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        Self {
            // The full logo, which the code still calls the badge.
            badge: assets.load(TITLE),
            landscape: assets.load(LANDSCAPE),
        }
    }
}

/// Everything of the loading screens, the camera included.
#[derive(Component)]
pub(super) struct LoadingPart;

/// The node that covers the window; the screens' parts are its children.
#[derive(Component)]
pub(super) struct Root;

/// A part of the boot field only.
#[derive(Component)]
pub(super) struct BootPart;

/// The badge, hidden until its picture has loaded.
#[derive(Component)]
pub(super) struct Badge;

/// The label that names the stage.
#[derive(Component)]
pub(super) struct StageLabel;

/// The percentage, empty while there is no count.
#[derive(Component)]
pub(super) struct PercentLabel;

/// The name of the HUD check's key in the hint.
#[derive(Component)]
pub(super) struct HintKey;

/// The lit part of a track: `None` is a segment going to and fro, a
/// number is that share filled from the left.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Bar(pub Option<u8>);

/// The camera the loading screens are drawn by, and the field itself with
/// the boot screen's parts. The camera is its own: before the world is
/// entered there is no other, and the first frame must not wait for one.
pub(super) fn spawn_boot(commands: &mut Commands, ui: &UiAssets, art: &Art) {
    let camera = commands
        .spawn((
            LoadingPart,
            Name::new("Loading screen camera"),
            Camera2d,
            Camera {
                order: CAMERA_ORDER,
                clear_color: ClearColorConfig::Custom(color::VOID),
                ..default()
            },
            Msaa::Off,
        ))
        .id();
    commands.spawn((
        LoadingPart,
        Root,
        Name::new("Loading screen"),
        UiTargetCamera(camera),
        GlobalZIndex(Z),
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            width: percent(100),
            height: percent(100),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(color::VOID),
        children![
            (BootPart, badge(art, BOOT_EMBLEM)),
            (
                BootPart,
                Fitted(BOOT_LABEL),
                Node {
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..fitted_node()
                },
                children![(
                    Text::new("STARTING WORMWOOD"),
                    ui.semibold(BOOT_TEXT),
                    FittedText(BOOT_TEXT),
                    TextColor(color::HOT),
                )],
            ),
            (BootPart, track(BOOT_TRACK)),
        ],
    ));
}

/// The world screen's parts, as children of the field. Without its
/// `landscape` (the picture did not load) the field stays plain.
pub(super) fn spawn_world(
    commands: &mut Commands,
    root: Entity,
    ui: &UiAssets,
    art: &Art,
    landscape: bool,
    key: &str,
) {
    commands.entity(root).with_children(|field| {
        if landscape {
            field.spawn((
                Name::new("Loading landscape"),
                Covers,
                fitted_node(),
                ImageNode {
                    image: art.landscape.clone(),
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                },
            ));
        }
        field.spawn(badge(art, WORLD_EMBLEM));
        field.spawn((
            Fitted(WORLD_STATUS),
            Node {
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::FlexEnd,
                ..fitted_node()
            },
            children![
                (
                    StageLabel,
                    Text::new(""),
                    ui.semibold(STAGE_TEXT),
                    FittedText(STAGE_TEXT),
                    TextColor(color::HOT),
                ),
                (
                    PercentLabel,
                    Text::new(""),
                    ui.semibold(PERCENT_TEXT),
                    FittedText(PERCENT_TEXT),
                    TextColor(color::HOT),
                ),
            ],
        ));
        field.spawn(track(WORLD_TRACK));
        field.spawn((
            Fitted(WORLD_HINT),
            Node {
                align_items: AlignItems::Center,
                column_gap: px(9),
                ..fitted_node()
            },
            children![
                hint_text(ui, "Hold"),
                (
                    Node {
                        border: UiRect::all(px(1)),
                        padding: UiRect::axes(px(7), px(2)),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BorderColor::all(color::STEEL),
                    children![(
                        HintKey,
                        Text::new(key),
                        ui.semibold(HINT_KEYCAP_TEXT),
                        FittedText(HINT_KEYCAP_TEXT),
                        TextColor(color::HOT),
                    )],
                ),
                hint_text(ui, "to check your HUD."),
            ],
        ));
    });
}

fn hint_text(ui: &UiAssets, text: &str) -> impl Bundle + use<> {
    (
        Text::new(text),
        ui.regular(HINT_TEXT),
        FittedText(HINT_TEXT),
        TextColor(color::BONE),
    )
}

/// The badge at a place of the drawing. An image that has not loaded is
/// not drawn at all, so the field is plain until it has.
fn badge(art: &Art, at: crate::ui::menus::layout::Rect) -> impl Bundle + use<> {
    (
        Badge,
        Fitted(at),
        fitted_node(),
        ImageNode::new(art.badge.clone()),
        Visibility::Hidden,
    )
}

/// A track with its lit part, which starts as the moving segment.
fn track(at: crate::ui::menus::layout::Rect) -> impl Bundle + use<> {
    (
        Fitted(at),
        fitted_node(),
        BackgroundColor(color::TRACK),
        children![(
            Bar(None),
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                height: percent(100),
                ..default()
            },
            BackgroundColor(color::GOLD),
        )],
    )
}

/// Where the moving segment's left edge is, as a share of the room it has
/// to move in: to the far end and back, easing at the turns.
fn sweep(seconds: f32) -> f32 {
    let phase = (seconds / SWEEP_SECONDS).rem_euclid(2.0);
    let along = if phase <= 1.0 { phase } else { 2.0 - phase };
    along * along * (3.0 - 2.0 * along)
}

/// Draws every bar: the counted ones filled from the left, the others as
/// the segment moving on the real clock (the game's stands still).
pub(super) fn draw_bars(time: Res<Time<Real>>, mut bars: Query<(&Bar, &mut Node)>) {
    for (bar, mut node) in &mut bars {
        let (left, width) = match bar.0 {
            Some(percent) => (0.0, f32::from(percent.min(100))),
            None => (
                sweep(time.elapsed_secs()) * (1.0 - BOOT_SEGMENT) * 100.0,
                BOOT_SEGMENT * 100.0,
            ),
        };
        let placed = (percent(left), percent(width));
        if (node.left, node.width) != placed {
            (node.left, node.width) = placed;
        }
    }
}

/// Shows the badge once its picture is there.
pub(super) fn show_badge(
    art: Res<Art>,
    images: Res<Assets<Image>>,
    mut badges: Query<&mut Visibility, With<Badge>>,
) {
    if !images.contains(&art.badge) {
        return;
    }
    for mut visibility in &mut badges {
        visibility.set_if_neq(Visibility::Inherited);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_segment_goes_to_the_far_end_and_back() {
        assert_eq!(sweep(0.0), 0.0);
        assert!((sweep(SWEEP_SECONDS) - 1.0).abs() < 1e-5);
        assert!(sweep(2.0 * SWEEP_SECONDS).abs() < 1e-5);
        assert!((sweep(0.5 * SWEEP_SECONDS) - 0.5).abs() < 1e-5);
        // Back the way it came.
        let out = sweep(0.3 * SWEEP_SECONDS);
        let back = sweep(1.7 * SWEEP_SECONDS);
        assert!((out - back).abs() < 1e-5);
        for step in 0..200 {
            let at = sweep(step as f32 * 0.05);
            assert!((0.0..=1.0).contains(&at));
        }
    }
}
