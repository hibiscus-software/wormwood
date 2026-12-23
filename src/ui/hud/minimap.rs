/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Round minimap, top right, with X and Y underneath: the only round
//! panel of the HUD. [`super::feed`] writes [`HudMinimap`]; with no map
//! sheet the dial keeps its heading and grid reference and says so.
//!
//! The map face is a [`UiMaterial`] (`assets/shaders/ui/minimap.wesl`)
//! because UI clipping is rectangular. Everything else is ordinary nodes
//! on top.

use bevy::{
    prelude::*, reflect::TypePath, render::render_resource::AsBindGroup, shader::ShaderRef,
};

use super::{
    HUD_Z, HudLayout, HudRoot, HudSystems, rebuild,
    visibility::{HudGroup, HudShown, Ink, hud_text},
};
use crate::ui::theme::{UiAssets, color, metric};

const GROUP: HudGroup = HudGroup::Minimap;
const SHADER: &str = "shaders/ui/minimap.wesl";
/// Diameter of the dial at 100%, in logical px.
const SIZE: f32 = 176.0;
const RADIUS: f32 = SIZE / 2.0;
const MAP_ALPHA: f32 = 0.86;
const BASE_ALPHA_MAP: f32 = 0.38;
const BASE_ALPHA_EMPTY: f32 = 0.20;
const GRID_ALPHA: f32 = 0.22;
const RIM_ALPHA: f32 = 0.75;
const ARROW: f32 = 16.0;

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
    /// x: strength of the whole face, 0 to 1.
    #[uniform(6)]
    fade: Vec4,
}

impl UiMaterial for MinimapMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

impl MinimapMaterial {
    fn new(minimap: &HudMinimap, strength: f32) -> Self {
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
            fade: Vec4::new(strength, 0.0, 0.0, 0.0),
        }
    }

    fn differs(&self, other: &Self) -> bool {
        self.view != other.view
            || self.turn != other.turn
            || self.base != other.base
            || self.grid != other.grid
            || self.map != other.map
            || self.fade != other.fade
    }
}

/// Degrees the map is turned: the heading when heading-up, nothing when north-up.
fn map_turn(minimap: &HudMinimap) -> f32 {
    match minimap.mode {
        MinimapMode::HeadingUp => minimap.heading,
        MinimapMode::NorthUp => 0.0,
    }
}

/// Metres as the grid reference prints them: whole, four figures at least.
fn grid_figure(metres: f32) -> String {
    format!("{:04}", metres.round() as i32)
}

#[derive(Component)]
struct MinimapFace;
/// Rim ticks and the N; turns against the map so north stays north.
#[derive(Component)]
struct MinimapBezel;
/// Counter-turned so the letter stays upright.
#[derive(Component)]
struct MinimapNorth;
/// Arrow, its shadow and the view cone; they turn only in north-up mode.
#[derive(Component)]
struct MinimapPointer;
#[derive(Component)]
struct MinimapRim;
#[derive(Component)]
struct MinimapEmptyLabel;
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum MinimapText {
    X,
    Y,
    Range,
}

pub struct MinimapPlugin;

impl Plugin for MinimapPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(UiMaterialPlugin::<MinimapMaterial>::default())
            .init_resource::<HudMinimap>()
            .add_systems(
                Update,
                (
                    spawn_minimap.run_if(rebuild).in_set(HudSystems::Build),
                    update_minimap.in_set(HudSystems::Fill),
                ),
            );
    }
}

fn at(layout: &HudLayout, left: f32, top: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: layout.px(left),
        top: layout.px(top),
        width: layout.px(width),
        height: layout.px(height),
        ..default()
    }
}

fn ring(layout: &HudLayout, left: f32, top: f32, diameter: f32, edge: Color) -> impl Bundle {
    (
        Node {
            border: UiRect::all(px(metric::HAIRLINE)),
            border_radius: BorderRadius::MAX,
            ..at(layout, left, top, diameter, diameter)
        },
        Ink::edge(GROUP, edge),
    )
}

/// A tick of the rim: a hairline `length` long, across or along.
fn tick(layout: &HudLayout, left: f32, top: f32, length: f32, upright: bool) -> impl Bundle {
    let (width, height) = if upright {
        (px(metric::HAIRLINE), layout.px(length))
    } else {
        (layout.px(length), px(metric::HAIRLINE))
    };
    (
        Node {
            width,
            height,
            ..at(layout, left, top, 0.0, 0.0)
        },
        Ink::new(GROUP, color::HOT),
    )
}

fn coordinate(ui: &UiAssets, layout: &HudLayout, label: &str, kind: MinimapText) -> impl Bundle {
    (
        Node {
            align_items: AlignItems::Baseline,
            column_gap: layout.px(5.0),
            ..default()
        },
        children![
            hud_text(GROUP, label, ui.semibold(layout.len(10.0)), color::BONE),
            (
                kind,
                hud_text(GROUP, "0000", ui.semibold(layout.len(13.0)), color::HOT),
            ),
        ],
    )
}

fn spawn_minimap(
    mut commands: Commands,
    ui: Res<UiAssets>,
    layout: Res<HudLayout>,
    minimap: Res<HudMinimap>,
    mut materials: ResMut<Assets<MinimapMaterial>>,
) {
    let layout = &*layout;
    let pointer = |left: f32, top: f32, size: f32, image: &Handle<Image>, tint: Color| {
        (
            MinimapPointer,
            at(layout, left, top, size, size),
            ImageNode {
                image: image.clone(),
                color: tint,
                ..default()
            },
            UiTransform::IDENTITY,
            Ink::new(GROUP, tint),
        )
    };
    let mid = RADIUS - ARROW / 2.0;
    // One logical pixel, in the dial's own units.
    let one = 1.0 / layout.scale;

    commands.spawn((
        HudRoot(GROUP),
        GlobalZIndex(HUD_Z),
        Node {
            position_type: PositionType::Absolute,
            top: px(metric::HUD_DIAL_MARGIN),
            right: px(metric::HUD_DIAL_MARGIN),
            width: layout.px(SIZE),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: layout.px(6.0),
            ..default()
        },
        children![
            (
                Node {
                    width: layout.px(SIZE),
                    height: layout.px(SIZE),
                    ..default()
                },
                children![
                    ring(layout, one, one, SIZE, color::VOID.with_alpha(0.6)),
                    (
                        MinimapFace,
                        at(layout, 0.0, 0.0, SIZE, SIZE),
                        MaterialNode(materials.add(MinimapMaterial::new(&minimap, 0.0))),
                    ),
                    pointer(0.0, 0.0, SIZE, &ui.view_cone, color::HOT.with_alpha(0.09)),
                    ring(
                        layout,
                        RADIUS / 2.0,
                        RADIUS / 2.0,
                        RADIUS,
                        color::STEEL.with_alpha(0.35)
                    ),
                    (
                        MinimapRim,
                        ring(layout, 0.0, 0.0, SIZE, color::STEEL.with_alpha(RIM_ALPHA)),
                    ),
                    (
                        MinimapBezel,
                        at(layout, 0.0, 0.0, SIZE, SIZE),
                        UiTransform::IDENTITY,
                        children![
                            tick(layout, RADIUS, one, 3.0, true),
                            tick(layout, SIZE - 7.0 - one, RADIUS, 7.0, false),
                            tick(layout, RADIUS, SIZE - 7.0 - one, 7.0, true),
                            tick(layout, one, RADIUS, 7.0, false),
                            (
                                MinimapNorth,
                                Node {
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    ..at(layout, RADIUS - 10.0, 3.0, 20.0, 16.0)
                                },
                                UiTransform::IDENTITY,
                                children![hud_text(
                                    GROUP,
                                    "N",
                                    ui.semibold(layout.len(12.0)),
                                    color::AMBER
                                )],
                            ),
                        ],
                    ),
                    pointer(
                        mid + one,
                        mid + one,
                        ARROW,
                        &ui.player_arrow,
                        color::VOID.with_alpha(metric::HUD_SHADOW_ALPHA)
                    ),
                    pointer(mid, mid, ARROW, &ui.player_arrow, color::HOT),
                    (
                        MinimapEmptyLabel,
                        Node {
                            justify_content: JustifyContent::Center,
                            ..at(layout, 0.0, RADIUS + 27.0, SIZE, 14.0)
                        },
                        children![hud_text(
                            GROUP,
                            "NO MAP DATA",
                            ui.semibold(layout.len(10.0)),
                            color::BONE.with_alpha(0.6)
                        )],
                    ),
                    (
                        Node {
                            justify_content: JustifyContent::FlexEnd,
                            ..at(layout, 0.0, SIZE - 13.0, SIZE - 2.0, 14.0)
                        },
                        children![(
                            MinimapText::Range,
                            hud_text(GROUP, "", ui.regular(layout.len(10.0)), color::BONE),
                        )],
                    ),
                ],
            ),
            (
                Node {
                    column_gap: layout.px(14.0),
                    ..default()
                },
                children![
                    coordinate(&ui, layout, "X", MinimapText::X),
                    coordinate(&ui, layout, "Y", MinimapText::Y),
                ],
            ),
        ],
    ));
}

/// The parts of the dial that turn.
type Turning = Or<(With<MinimapBezel>, With<MinimapNorth>, With<MinimapPointer>)>;

fn update_minimap(
    (minimap, shown): (Res<HudMinimap>, Res<HudShown>),
    mut materials: ResMut<Assets<MinimapMaterial>>,
    face: Single<&MaterialNode<MinimapMaterial>, With<MinimapFace>>,
    mut turns: Query<(&mut UiTransform, Has<MinimapBezel>, Has<MinimapNorth>), Turning>,
    mut rim: Single<&mut Ink, With<MinimapRim>>,
    mut empty: Single<&mut Node, With<MinimapEmptyLabel>>,
    mut texts: Query<(&MinimapText, &mut Text)>,
) {
    let wanted = MinimapMaterial::new(&minimap, shown.of(GROUP));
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
    let line = if has_map { color::BONE } else { color::STEEL }.with_alpha(RIM_ALPHA);
    if rim.edge != line {
        rim.edge = line;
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
            MinimapText::X => grid_figure(minimap.grid.x),
            MinimapText::Y => grid_figure(minimap.grid.y),
            MinimapText::Range => format!("{} M", minimap.range.round() as i32),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_figures_are_whole_and_padded() {
        assert_eq!(grid_figure(937.4), "0937");
        assert_eq!(grid_figure(1481.6), "1482");
        assert_eq!(grid_figure(12345.0), "12345");
        assert_eq!(grid_figure(0.0), "0000");
    }

    #[test]
    fn heading_up_turns_the_map_and_north_up_does_not() {
        let mut minimap = HudMinimap {
            heading: 90.0,
            ..default()
        };
        assert_eq!(map_turn(&minimap), 90.0);
        minimap.mode = MinimapMode::NorthUp;
        assert_eq!(map_turn(&minimap), 0.0);
    }

    #[test]
    fn the_face_fades_with_its_group() {
        let minimap = HudMinimap::default();
        let full = MinimapMaterial::new(&minimap, 1.0);
        let half = MinimapMaterial::new(&minimap, 0.5);
        assert!(full.differs(&half));
        assert!(!full.differs(&MinimapMaterial::new(&minimap, 1.0)));
        // No sheet: no map is sampled, the fainter base is used.
        assert_eq!(full.turn.w, 0.0);
    }
}
