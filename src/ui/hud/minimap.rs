/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Round minimap, top right, with X and Y underneath. [`super::feed`]
//! writes [`HudMinimap`]; with no map set it shows a bare grid.
//!
//! The map face is a [`UiMaterial`] (`assets/shaders/ui/minimap.wesl`)
//! because UI clipping is rectangular. Everything else is ordinary nodes on
//! top.

use bevy::{
    prelude::*, reflect::TypePath, render::render_resource::AsBindGroup, shader::ShaderRef,
};

use super::{HUD_Z, HudRoot};
use crate::ui::theme::{UiAssets, color, hud_shadow, hud_shadow_faded, metric};

const SHADER: &str = "shaders/ui/minimap.wesl";
/// Diameter of the dial, in logical px.
const SIZE: f32 = 176.0;
const RADIUS: f32 = SIZE / 2.0;
const MAP_ALPHA: f32 = 0.86;
const BASE_ALPHA_MAP: f32 = 0.38;
const BASE_ALPHA_EMPTY: f32 = 0.20;
const GRID_ALPHA: f32 = 0.22;
const RIM_ALPHA: f32 = 0.75;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MinimapMode {
    /// The map turns so the player's heading is always up.
    #[default]
    HeadingUp,
    /// The map stays north-up; the arrow and view cone turn instead.
    #[expect(dead_code, reason = "nothing switches the mode yet")]
    NorthUp,
}

/// A north-up map image and the world rectangle it covers.
#[derive(Debug, Clone, PartialEq)]
pub struct MinimapSheet {
    pub image: Handle<Image>,
    /// World position of the image's top-left (north-west) corner.
    pub world_min: Vec2,
    /// World size the image spans: x eastward, y southward.
    pub world_size: Vec2,
}

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct HudMinimap {
    pub sheet: Option<MinimapSheet>,
    /// Player position on the ground plane: x east, y south (Bevy's world x and z).
    pub position: Vec2,
    /// Where the player is looking, in degrees: 0 = north, 90 = east.
    pub heading: f32,
    /// The grid reference shown under the dial: metres east of the map's
    /// west edge and north of its south edge.
    pub grid: Vec2,
    /// World distance from the centre of the dial to its rim.
    pub range: f32,
    pub mode: MinimapMode,
}

impl Default for HudMinimap {
    fn default() -> Self {
        Self {
            sheet: None,
            position: Vec2::ZERO,
            heading: 0.0,
            grid: Vec2::ZERO,
            range: 150.0,
            mode: MinimapMode::default(),
        }
    }
}

#[derive(AsBindGroup, Asset, TypePath, Debug, Clone)]
pub struct MinimapMaterial {
    /// xy: player position in map UV. zw: map UV covered by one radius.
    #[uniform(0)]
    view: Vec4,
    /// x, y: cos and sin of the map turn. z: map opacity. w: 1 if a map is bound.
    #[uniform(1)]
    turn: Vec4,
    #[uniform(2)]
    base: Vec4,
    #[uniform(3)]
    grid: Vec4,
    #[texture(4)]
    #[sampler(5)]
    map: Option<Handle<Image>>,
}

impl UiMaterial for MinimapMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

impl MinimapMaterial {
    fn new(minimap: &HudMinimap) -> Self {
        let (view, has_map) = match &minimap.sheet {
            Some(sheet) => {
                let size = sheet.world_size.max(Vec2::splat(f32::EPSILON));
                let center = (minimap.position - sheet.world_min) / size;
                let reach = Vec2::splat(minimap.range) / size;
                (center.extend(reach.x).extend(reach.y), 1.0)
            }
            None => (Vec4::new(0.5, 0.5, 0.0, 0.0), 0.0),
        };
        let (sin, cos) = map_turn(minimap).to_radians().sin_cos();
        let base_alpha = if has_map > 0.0 {
            BASE_ALPHA_MAP
        } else {
            BASE_ALPHA_EMPTY
        };
        Self {
            view,
            turn: Vec4::new(cos, sin, MAP_ALPHA, has_map),
            base: color::VOID.with_alpha(base_alpha).to_linear().to_vec4(),
            grid: color::STEEL.with_alpha(GRID_ALPHA).to_linear().to_vec4(),
            map: minimap.sheet.as_ref().map(|sheet| sheet.image.clone()),
        }
    }

    fn differs(&self, other: &Self) -> bool {
        self.view != other.view
            || self.turn != other.turn
            || self.base != other.base
            || self.grid != other.grid
            || self.map != other.map
    }
}

/// Degrees the map is turned: the heading when heading-up, nothing when north-up.
fn map_turn(minimap: &HudMinimap) -> f32 {
    match minimap.mode {
        MinimapMode::HeadingUp => minimap.heading,
        MinimapMode::NorthUp => 0.0,
    }
}

#[derive(Component)]
pub struct MinimapFace;
/// Rim ticks and the N; turns against the map so north stays north.
#[derive(Component)]
pub struct MinimapBezel;
/// Counter-turned so the letter stays upright.
#[derive(Component)]
pub struct MinimapNorth;
/// Arrow, its shadow and the view cone; they turn only in north-up mode.
#[derive(Component)]
pub struct MinimapPointer;
#[derive(Component)]
pub struct MinimapRim;
#[derive(Component)]
pub struct MinimapEmptyLabel;
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinimapText {
    X,
    Y,
    Range,
}

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(UiMaterialPlugin::<MinimapMaterial>::default())
            .add_plugins(MinimapCorePlugin);
    }
}

/// Everything but the render-side material plugin, so it can run headless.
pub struct MinimapCorePlugin;

impl Plugin for MinimapCorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudMinimap>()
            .add_systems(Startup, spawn_minimap)
            .add_systems(Update, update_minimap);
    }
}

fn at(left: f32, top: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(left),
        top: px(top),
        width: px(width),
        height: px(height),
        ..default()
    }
}

fn ring(left: f32, top: f32, diameter: f32) -> Node {
    Node {
        border: UiRect::all(px(metric::HAIRLINE)),
        border_radius: BorderRadius::MAX,
        ..at(left, top, diameter, diameter)
    }
}

fn tick(left: f32, top: f32, width: f32, height: f32) -> impl Bundle {
    (at(left, top, width, height), BackgroundColor(color::HOT))
}

fn coordinate(ui: &UiAssets, label: &str, kind: MinimapText) -> impl Bundle {
    (
        Node {
            align_items: AlignItems::Baseline,
            column_gap: px(5),
            ..default()
        },
        children![
            (
                Text::new(label),
                ui.semibold(10.0),
                TextColor(color::BONE),
                hud_shadow(),
            ),
            (
                kind,
                Text::new("0000"),
                ui.semibold(13.0),
                TextColor(color::HOT),
                hud_shadow(),
            ),
        ],
    )
}

fn spawn_minimap(
    mut commands: Commands,
    ui: Res<UiAssets>,
    minimap: Res<HudMinimap>,
    mut materials: ResMut<Assets<MinimapMaterial>>,
) {
    let pointer = |left: f32, top: f32, size: f32, image: &Handle<Image>, tint: Color| {
        (
            MinimapPointer,
            at(left, top, size, size),
            ImageNode {
                image: image.clone(),
                color: tint,
                ..default()
            },
            UiTransform::IDENTITY,
        )
    };
    let shadow = color::VOID.with_alpha(metric::HUD_SHADOW_ALPHA);
    let mid = RADIUS - 8.0;

    commands.spawn((
        HudRoot,
        GlobalZIndex(HUD_Z),
        Node {
            position_type: PositionType::Absolute,
            top: px(metric::HUD_MARGIN),
            right: px(metric::HUD_MARGIN),
            width: px(SIZE),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(6),
            ..default()
        },
        children![
            (
                Node {
                    width: px(SIZE),
                    height: px(SIZE),
                    ..default()
                },
                children![
                    (
                        ring(1.0, 1.0, SIZE),
                        BorderColor::all(color::VOID.with_alpha(0.6))
                    ),
                    (
                        MinimapFace,
                        at(0.0, 0.0, SIZE, SIZE),
                        MaterialNode(materials.add(MinimapMaterial::new(&minimap))),
                    ),
                    pointer(0.0, 0.0, SIZE, &ui.view_cone, color::HOT.with_alpha(0.09)),
                    (
                        ring(RADIUS / 2.0, RADIUS / 2.0, RADIUS),
                        BorderColor::all(color::STEEL.with_alpha(0.35)),
                    ),
                    (
                        MinimapRim,
                        ring(0.0, 0.0, SIZE),
                        BorderColor::all(color::STEEL.with_alpha(RIM_ALPHA)),
                    ),
                    (
                        MinimapBezel,
                        at(0.0, 0.0, SIZE, SIZE),
                        UiTransform::IDENTITY,
                        children![
                            tick(RADIUS, 1.0, 1.0, 3.0),
                            tick(SIZE - 8.0, RADIUS, 7.0, 1.0),
                            tick(RADIUS, SIZE - 8.0, 1.0, 7.0),
                            tick(1.0, RADIUS, 7.0, 1.0),
                            (
                                MinimapNorth,
                                Node {
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    ..at(RADIUS - 10.0, 3.0, 20.0, 16.0)
                                },
                                UiTransform::IDENTITY,
                                children![(
                                    Text::new("N"),
                                    ui.semibold(12.0),
                                    TextColor(color::AMBER),
                                    hud_shadow(),
                                )],
                            ),
                        ],
                    ),
                    pointer(mid + 1.0, mid + 1.0, 16.0, &ui.player_arrow, shadow),
                    pointer(mid, mid, 16.0, &ui.player_arrow, color::HOT),
                    (
                        MinimapEmptyLabel,
                        Node {
                            justify_content: JustifyContent::Center,
                            ..at(0.0, RADIUS + 27.0, SIZE, 14.0)
                        },
                        children![(
                            Text::new("NO MAP DATA"),
                            ui.semibold(9.0),
                            TextColor(color::BONE.with_alpha(0.6)),
                            hud_shadow_faded(0.6),
                        )],
                    ),
                    (
                        Node {
                            justify_content: JustifyContent::FlexEnd,
                            ..at(0.0, SIZE - 13.0, SIZE - 2.0, 14.0)
                        },
                        children![(
                            MinimapText::Range,
                            Text::new(""),
                            ui.regular(10.0),
                            TextColor(color::BONE),
                            hud_shadow(),
                        )],
                    ),
                ],
            ),
            (
                Node {
                    column_gap: px(14),
                    ..default()
                },
                children![
                    coordinate(&ui, "X", MinimapText::X),
                    coordinate(&ui, "Y", MinimapText::Y),
                ],
            ),
        ],
    ));
}

/// The parts of the dial that turn.
type Turning = Or<(With<MinimapBezel>, With<MinimapNorth>, With<MinimapPointer>)>;

fn update_minimap(
    minimap: Res<HudMinimap>,
    mut materials: ResMut<Assets<MinimapMaterial>>,
    face: Single<&MaterialNode<MinimapMaterial>, With<MinimapFace>>,
    mut turns: Query<(&mut UiTransform, Has<MinimapBezel>, Has<MinimapNorth>), Turning>,
    mut rim: Single<&mut BorderColor, With<MinimapRim>>,
    mut empty: Single<&mut Node, With<MinimapEmptyLabel>>,
    mut texts: Query<(&MinimapText, &mut Text)>,
) {
    let wanted = MinimapMaterial::new(&minimap);
    if materials
        .get(&face.0)
        .is_some_and(|current| current.differs(&wanted))
        && let Some(mut material) = materials.get_mut(&face.0)
    {
        *material = wanted;
    }

    // UI rotation is clockwise. The bezel carries north round the rim, the N
    // is turned back upright, and the pointer shows where the player faces.
    let turn = map_turn(&minimap);
    let look = minimap.heading - turn;
    for (mut transform, bezel, north) in &mut turns {
        let degrees = if bezel {
            -turn
        } else if north {
            turn
        } else {
            look
        };
        let rotation = Rot2::degrees(degrees);
        if transform.rotation != rotation {
            transform.rotation = rotation;
        }
    }

    let has_map = minimap.sheet.is_some();
    let line =
        BorderColor::all(if has_map { color::BONE } else { color::STEEL }.with_alpha(RIM_ALPHA));
    if **rim != line {
        **rim = line;
    }
    let display = if has_map {
        Display::None
    } else {
        Display::Flex
    };
    if empty.display != display {
        empty.display = display;
    }

    for (kind, mut text) in &mut texts {
        let value = match kind {
            MinimapText::X => format!("{:04}", minimap.grid.x.round() as i32),
            MinimapText::Y => format!("{:04}", minimap.grid.y.round() as i32),
            MinimapText::Range => format!("{} M", minimap.range.round() as i32),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}
