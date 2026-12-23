/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Puts the parts of the menus and loading screens where the drawing has
//! them (`layout`), whatever the window's shape: inside the largest
//! centred 16:9 area, with backgrounds covering the whole window.

use bevy::{prelude::*, window::PrimaryWindow};

use super::layout::{DRAWING, Rect};

/// Type never gets smaller than this, logical pixels: a narrow window
/// shrinks the drawing, and its text must stay readable.
const SMALLEST_TEXT: f32 = 12.0;

/// A node placed at a rectangle of the drawing.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Fitted(pub Rect);

/// Text set at a size of the drawing.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct FittedText(pub f32);

/// A picture of the drawing's shape that covers the whole window, cut
/// where it overhangs.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Covers;

/// The node for something [`Fitted`]: placed by [`fit`] before it is seen.
pub fn fitted_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        ..default()
    }
}

/// The window in the UI's own units.
fn viewport(window: &Window, scale: &UiScale) -> Vec2 {
    window.size() / scale.0.max(f32::EPSILON)
}

/// Where a picture of the drawing's shape goes to cover a viewport.
fn cover(view: Vec2) -> Rect {
    let scale = (view.x / DRAWING.0).max(view.y / DRAWING.1);
    let size = Vec2::new(DRAWING.0, DRAWING.1) * scale;
    let at = (view - size) * 0.5;
    Rect(at.x, at.y, size.x, size.y)
}

fn place(node: &mut Mut<Node>, Rect(left, top, width, height): Rect) {
    let placed = (px(left), px(top), px(width), px(height));
    if (node.left, node.top, node.width, node.height) != placed {
        (node.left, node.top, node.width, node.height) = placed;
    }
}

/// Keeps everything placed as the window and the UI's scale change.
pub(super) fn fit(
    window: Single<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mut nodes: Query<(&Fitted, &mut Node), Without<Covers>>,
    mut covers: Query<&mut Node, With<Covers>>,
    mut texts: Query<(&FittedText, &mut TextFont)>,
) {
    let view = viewport(&window, &scale);
    for (fitted, mut node) in &mut nodes {
        place(&mut node, fitted.0.fit(view.x, view.y));
    }
    for mut node in &mut covers {
        place(&mut node, cover(view));
    }
    let shrink = Rect::scale(view.x, view.y);
    for (text, mut font) in &mut texts {
        let size = FontSize::Px((text.0 * shrink).max(SMALLEST_TEXT));
        if font.font_size != size {
            font.font_size = size;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_fills_any_shape_and_keeps_its_own() {
        for view in [
            Vec2::new(1920.0, 1080.0),
            Vec2::new(2580.0, 1080.0),
            Vec2::new(1350.0, 1080.0),
        ] {
            let Rect(left, top, width, height) = cover(view);
            assert!(left <= 0.0 && top <= 0.0);
            assert!(left + width >= view.x && top + height >= view.y);
            assert!((width / height - 16.0 / 9.0).abs() < 1e-4);
            // Centred: it overhangs as much on one side as on the other.
            assert!((left + width - view.x + left).abs() < 1e-3);
        }
        assert_eq!(
            cover(Vec2::new(1920.0, 1080.0)),
            Rect(0.0, 0.0, 1920.0, 1080.0)
        );
    }
}
