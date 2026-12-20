/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Texture layers that sit inside a node, behind its content.

use bevy::{prelude::*, ui::widget::NodeImageMode};

use crate::ui::theme::TEXTURE_SCALE;

fn cover() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(0),
        top: px(0),
        width: percent(100),
        height: percent(100),
        ..default()
    }
}

/// A seamless texture repeated at native density, tinted by `color`.
pub fn tiled_layer(image: Handle<Image>, color: Color) -> impl Bundle {
    (
        cover(),
        ImageNode {
            image,
            color,
            image_mode: NodeImageMode::Tiled {
                tile_x: true,
                tile_y: true,
                stretch_value: TEXTURE_SCALE,
            },
            ..default()
        },
    )
}

/// A gradient or overlay stretched to the node, tinted by `color`.
pub fn stretched_layer(image: Handle<Image>, color: Color) -> impl Bundle {
    (
        cover(),
        ImageNode {
            image,
            color,
            image_mode: NodeImageMode::Stretch,
            ..default()
        },
    )
}
