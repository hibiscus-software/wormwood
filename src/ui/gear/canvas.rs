/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Gear screen's drawing surface: a 1920 by 1080 canvas, centred in
//! the window and scaled with the rest of the UI, on which the screen is
//! painted the way its prototype is (`docs/ui/gear/`): rectangles, outlines,
//! text set on a baseline and pictures, at the prototype's coordinates.
//!
//! The screen is painted afresh each frame into a few [`Layer`]s; a layer
//! whose marks are the same as last frame's is left as it is, and one that
//! changed has its nodes made again. The pointer is found on the same
//! canvas ([`Canvas::pointer`]), so what is drawn and what is hit are one
//! set of numbers.

use bevy::{
    prelude::*,
    ui::{BackgroundGradient, ColorStop, LinearGradient, UiTransform, widget::NodeImageMode},
};

use crate::ui::theme::UiAssets;

pub const WIDTH: f32 = 1920.0;
pub const HEIGHT: f32 = 1080.0;
/// Above the HUD and under the pause menu.
const GEAR_Z: i32 = 40;
/// From the top of a line of text down to its baseline, as a share of the
/// type size (Roboto Condensed in a line 1.2 times its size).
const BASELINE: f32 = 0.94;
/// The widest a line of centred or right-set text is taken to be.
const TEXT_ROOM: f32 = 700.0;

/// A colour written as in the prototype: `0xRRGGBB`.
pub const fn hex(rgb: u32) -> Color {
    Color::srgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// What is painted over what.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// The panel: frames, headings, slots and grids.
    Panel,
    /// The items in the panel.
    Items,
    /// Contents windows, and the items in them.
    Windows,
    /// The Modding window, over the contents windows.
    Modding,
    /// The inspector over everything else.
    Inspector,
    /// What follows the pointer: the menu, the ghosts of a drag, notices.
    Float,
}

impl Layer {
    pub const ALL: [Self; 6] = [
        Self::Panel,
        Self::Items,
        Self::Windows,
        Self::Modding,
        Self::Inspector,
        Self::Float,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Middle,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Fill,
    /// From the first colour at the top, through the second at this share
    /// of the height, to the mark's own colour at the bottom.
    Gradient(Color, Color, f32),
    /// An outline this thick, inside the rectangle.
    Outline(f32),
    /// A dashed outline (a drawn one: dashes of this length).
    Dashed(f32),
    /// A picture stretched over the rectangle, turned by quarter turns.
    Picture {
        image: Handle<Image>,
        turns: u8,
    },
    /// A picture repeated over the rectangle.
    Tiled(Handle<Image>),
    /// A straight line from `(x, y)` to this point, so thick; with a
    /// dash, drawn in dashes of that length with gaps as long.
    Line {
        to: (f32, f32),
        thickness: f32,
        dash: Option<f32>,
    },
    /// Text: `x` is where it starts, is centred or ends, `y` its
    /// baseline. `shadow` sets a dark copy under it.
    Text {
        text: String,
        size: f32,
        bold: bool,
        align: Align,
        shadow: bool,
    },
}

/// One mark on the canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: Color,
    pub shape: Shape,
    /// The rectangle outside which it is not drawn.
    pub clip: Option<[f32; 4]>,
}

/// Paints into one layer.
pub struct Painter<'a> {
    marks: &'a mut Vec<Mark>,
    clip: Option<[f32; 4]>,
}

impl Painter<'_> {
    fn push(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, shape: Shape) {
        self.marks.push(Mark {
            x,
            y,
            w,
            h,
            color,
            shape,
            clip: self.clip,
        });
    }

    /// Everything painted until [`Self::unclip`] is cut to this rectangle.
    pub fn clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.clip = Some([x, y, w, h]);
    }

    pub fn unclip(&mut self) {
        self.clip = None;
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, alpha: f32) {
        self.push(x, y, w, h, color.with_alpha(alpha), Shape::Fill);
    }

    pub fn gradient(&mut self, at: [f32; 4], top: Color, middle: Color, share: f32, bottom: Color) {
        let [x, y, w, h] = at;
        self.push(x, y, w, h, bottom, Shape::Gradient(top, middle, share));
    }

    /// A one-pixel outline.
    pub fn outline(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, alpha: f32) {
        self.push(x, y, w, h, color.with_alpha(alpha), Shape::Outline(1.0));
    }

    pub fn thick_outline(&mut self, at: [f32; 4], color: Color, thickness: f32) {
        let [x, y, w, h] = at;
        self.push(x, y, w, h, color, Shape::Outline(thickness));
    }

    pub fn dashed(&mut self, at: [f32; 4], color: Color) {
        let [x, y, w, h] = at;
        self.push(x, y, w, h, color, Shape::Dashed(4.0));
    }

    pub fn picture(&mut self, at: [f32; 4], image: Handle<Image>, turns: u8, alpha: f32) {
        let [x, y, w, h] = at;
        let color = Color::WHITE.with_alpha(alpha);
        self.push(x, y, w, h, color, Shape::Picture { image, turns });
    }

    /// A white glyph, drawn in `color`.
    pub fn icon(&mut self, at: [f32; 4], image: Handle<Image>, color: Color) {
        let [x, y, w, h] = at;
        self.push(x, y, w, h, color, Shape::Picture { image, turns: 0 });
    }

    pub fn tiled(&mut self, at: [f32; 4], image: Handle<Image>, alpha: f32) {
        let [x, y, w, h] = at;
        self.push(
            x,
            y,
            w,
            h,
            Color::WHITE.with_alpha(alpha),
            Shape::Tiled(image),
        );
    }

    /// A straight line.
    pub fn line(&mut self, from: Vec2, to: Vec2, color: Color, thickness: f32) {
        let shape = Shape::Line {
            to: (to.x, to.y),
            thickness,
            dash: None,
        };
        self.push(from.x, from.y, 0.0, 0.0, color, shape);
    }

    /// A straight line in dashes of `dash` with gaps as long.
    pub fn dashed_line(&mut self, from: Vec2, to: Vec2, color: Color, dash: f32) {
        let shape = Shape::Line {
            to: (to.x, to.y),
            thickness: 1.0,
            dash: Some(dash),
        };
        self.push(from.x, from.y, 0.0, 0.0, color, shape);
    }

    #[allow(clippy::too_many_arguments)]
    fn write(
        &mut self,
        x: f32,
        y: f32,
        text: impl Into<String>,
        size: f32,
        color: Color,
        align: Align,
        bold: bool,
        shadow: bool,
    ) {
        let shape = Shape::Text {
            text: text.into(),
            size,
            bold,
            align,
            shadow,
        };
        self.push(x, y, 0.0, 0.0, color, shape);
    }

    /// Semibold text from `x`, on the baseline `y`.
    pub fn text(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, color: Color) {
        self.write(x, y, text, size, color, Align::Start, true, false);
    }

    /// Regular-weight text from `x`.
    pub fn light(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, color: Color) {
        self.write(x, y, text, size, color, Align::Start, false, false);
    }

    pub fn middle(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, color: Color) {
        self.write(x, y, text, size, color, Align::Middle, true, false);
    }

    /// Regular-weight text centred on `x`.
    pub fn light_middle(
        &mut self,
        x: f32,
        y: f32,
        text: impl Into<String>,
        size: f32,
        color: Color,
    ) {
        self.write(x, y, text, size, color, Align::Middle, false, false);
    }

    pub fn end(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, color: Color) {
        self.write(x, y, text, size, color, Align::End, true, false);
    }

    /// Regular-weight text ending at `x`.
    pub fn light_end(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, color: Color) {
        self.write(x, y, text, size, color, Align::End, false, false);
    }

    /// Semibold text ending at `x`, with a shadow: over a picture.
    pub fn label(&mut self, x: f32, y: f32, text: impl Into<String>, size: f32, color: Color) {
        self.write(x, y, text, size, color, Align::End, true, true);
    }
}

/// The canvas: what each layer shows, and where the pointer is on it.
#[derive(Resource, Default)]
pub struct Canvas {
    wanted: [Vec<Mark>; Layer::ALL.len()],
    shown: [Vec<Mark>; Layer::ALL.len()],
}

impl Canvas {
    /// Starts a layer again, empty.
    pub fn paint(&mut self, layer: Layer) -> Painter<'_> {
        let marks = &mut self.wanted[layer as usize];
        marks.clear();
        Painter { marks, clip: None }
    }

    /// Wipes every layer.
    pub fn clear(&mut self) {
        for marks in &mut self.wanted {
            marks.clear();
        }
    }
}

/// The node every layer hangs from: the whole window, dimmed.
#[derive(Component)]
pub(super) struct CanvasRoot;

#[derive(Component)]
pub(super) struct LayerRoot(Layer);

pub(super) fn build(app: &mut App) {
    app.init_resource::<Canvas>()
        .add_systems(Startup, spawn_roots);
}

fn spawn_roots(mut commands: Commands) {
    for layer in Layer::ALL {
        commands
            .spawn((
                CanvasRoot,
                Name::new(format!("Gear {layer:?}")),
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                GlobalZIndex(GEAR_Z + layer as i32),
                Visibility::Hidden,
                Pickable::IGNORE,
            ))
            .with_child((
                LayerRoot(layer),
                Node {
                    width: px(WIDTH),
                    height: px(HEIGHT),
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
    }
}

/// Where a point of the window (logical pixels) is on the canvas.
pub fn on_canvas(window: &Window, scale: f32, at: Vec2) -> Vec2 {
    let scale = scale.max(1e-3);
    let size = Vec2::new(window.width(), window.height()) / scale;
    at / scale - (size - Vec2::new(WIDTH, HEIGHT)) * 0.5
}

fn place(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        ..default()
    }
}

fn spawn_text(
    commands: &mut Commands,
    parent: Entity,
    ui: &UiAssets,
    mark: &Mark,
    at: Vec2,
    color: Color,
) {
    let Shape::Text {
        text,
        size,
        bold,
        align,
        ..
    } = &mark.shape
    else {
        return;
    };
    let font = if *bold {
        ui.semibold(*size)
    } else {
        ui.regular(*size)
    };
    let (left, justify) = match align {
        Align::Start => (at.x, JustifyContent::FlexStart),
        Align::Middle => (at.x - TEXT_ROOM * 0.5, JustifyContent::Center),
        Align::End => (at.x - TEXT_ROOM, JustifyContent::FlexEnd),
    };
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(left),
                top: px(at.y - size * BASELINE),
                width: px(TEXT_ROOM),
                justify_content: justify,
                ..default()
            },
            Pickable::IGNORE,
            ChildOf(parent),
        ))
        .with_child((
            Text::new(text.clone()),
            font,
            TextColor(color),
            TextLayout::no_wrap(),
            Pickable::IGNORE,
        ));
}

fn spawn_mark(commands: &mut Commands, parent: Entity, ui: &UiAssets, mark: &Mark, origin: Vec2) {
    let (x, y) = (mark.x - origin.x, mark.y - origin.y);
    let node = place(x, y, mark.w, mark.h);
    let made = match &mark.shape {
        Shape::Fill => commands.spawn((node, BackgroundColor(mark.color))).id(),
        Shape::Gradient(top, middle, share) => commands
            .spawn((
                node,
                BackgroundGradient::from(LinearGradient::to_bottom(vec![
                    ColorStop::percent(*top, 0.0),
                    ColorStop::percent(*middle, share * 100.0),
                    ColorStop::percent(mark.color, 100.0),
                ])),
            ))
            .id(),
        Shape::Outline(thickness) => commands
            .spawn((
                Node {
                    border: UiRect::all(px(*thickness)),
                    ..node
                },
                BorderColor::all(mark.color),
            ))
            .id(),
        Shape::Dashed(dash) => {
            let holder = commands.spawn(node).id();
            let mut along = 0.0;
            while along < mark.w {
                let len = dash.min(mark.w - along);
                for top in [0.0, mark.h - 1.0] {
                    commands.spawn((
                        place(along, top, len, 1.0),
                        BackgroundColor(mark.color),
                        ChildOf(holder),
                    ));
                }
                along += dash * 2.0;
            }
            let mut down = 0.0;
            while down < mark.h {
                let len = dash.min(mark.h - down);
                for left in [0.0, mark.w - 1.0] {
                    commands.spawn((
                        place(left, down, 1.0, len),
                        BackgroundColor(mark.color),
                        ChildOf(holder),
                    ));
                }
                down += dash * 2.0;
            }
            holder
        }
        Shape::Picture { image, turns } => {
            // Turned a quarter, the node is laid out the other way round
            // about the same centre and then rotated into place.
            let odd = turns % 2 == 1;
            let (w, h) = if odd {
                (mark.h, mark.w)
            } else {
                (mark.w, mark.h)
            };
            let node = place(x + (mark.w - w) * 0.5, y + (mark.h - h) * 0.5, w, h);
            commands
                .spawn((
                    node,
                    ImageNode {
                        image: image.clone(),
                        color: mark.color,
                        image_mode: NodeImageMode::Stretch,
                        ..default()
                    },
                    // Clockwise, as the item is turned.
                    UiTransform::from_rotation(Rot2::degrees(90.0 * f32::from(*turns))),
                ))
                .id()
        }
        Shape::Tiled(image) => commands
            .spawn((
                node,
                ImageNode {
                    image: image.clone(),
                    color: mark.color,
                    image_mode: NodeImageMode::Tiled {
                        tile_x: true,
                        tile_y: true,
                        stretch_value: 1.0,
                    },
                    ..default()
                },
            ))
            .id(),
        Shape::Line {
            to,
            thickness,
            dash,
        } => {
            // A thin node as long as the line (or one for each dash),
            // laid about its middle and turned to the line's angle.
            let from = Vec2::new(x, y);
            let along = Vec2::new(to.0 - origin.x, to.1 - origin.y) - from;
            let length = along.length();
            if length < 0.5 {
                return;
            }
            let turn = UiTransform::from_rotation(Rot2::radians(along.y.atan2(along.x)));
            let way = along / length;
            let piece = |commands: &mut Commands, start: f32, len: f32| {
                let middle = from + way * (start + len * 0.5);
                commands.spawn((
                    place(
                        middle.x - len * 0.5,
                        middle.y - thickness * 0.5,
                        len,
                        *thickness,
                    ),
                    BackgroundColor(mark.color),
                    turn,
                    Pickable::IGNORE,
                    ChildOf(parent),
                ));
            };
            match dash {
                None => piece(commands, 0.0, length),
                Some(dash) => {
                    let mut start = 0.0;
                    while start < length {
                        piece(commands, start, dash.min(length - start));
                        start += dash * 2.0;
                    }
                }
            }
            return;
        }
        Shape::Text { shadow, .. } => {
            if *shadow {
                let dark = hex(0x060706).with_alpha(mark.color.alpha() * 0.9);
                spawn_text(
                    commands,
                    parent,
                    ui,
                    mark,
                    Vec2::new(x + 1.0, y + 1.0),
                    dark,
                );
            }
            spawn_text(commands, parent, ui, mark, Vec2::new(x, y), mark.color);
            return;
        }
    };
    commands
        .entity(made)
        .insert((Pickable::IGNORE, ChildOf(parent)));
}

/// Makes the nodes of every layer that changed, and shows the canvas only
/// while something is painted on it.
pub(super) fn show(
    mut commands: Commands,
    ui: Res<UiAssets>,
    mut canvas: ResMut<Canvas>,
    layers: Query<(Entity, &LayerRoot)>,
    mut roots: Query<&mut Visibility, With<CanvasRoot>>,
) {
    let canvas = &mut *canvas;
    let painted = canvas.wanted.iter().any(|marks| !marks.is_empty());
    for mut visibility in &mut roots {
        visibility.set_if_neq(if painted {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (root, layer) in &layers {
        let index = layer.0 as usize;
        if canvas.wanted[index] == canvas.shown[index] {
            continue;
        }
        commands.entity(root).despawn_children();
        // Marks cut to the same rectangle, one after another, share a
        // clipping node.
        let mut clipped: Option<([f32; 4], Entity)> = None;
        for mark in &canvas.wanted[index] {
            let (parent, origin) = match mark.clip {
                None => {
                    clipped = None;
                    (root, Vec2::ZERO)
                }
                Some(clip) => {
                    let holder = match clipped {
                        Some((now, holder)) if now == clip => holder,
                        _ => commands
                            .spawn((
                                Node {
                                    overflow: Overflow::clip(),
                                    ..place(clip[0], clip[1], clip[2], clip[3])
                                },
                                Pickable::IGNORE,
                                ChildOf(root),
                            ))
                            .id(),
                    };
                    clipped = Some((clip, holder));
                    (holder, Vec2::new(clip[0], clip[1]))
                }
            };
            spawn_mark(&mut commands, parent, &ui, mark, origin);
        }
        canvas.shown[index].clone_from(&canvas.wanted[index]);
    }
}
