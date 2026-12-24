/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! In-game HUD (`docs/ui/WORMWOOD_UI_V3.md`): weather and clock (top
//! left), the compass (top centre), the minimap (top right), the weapon
//! (bottom right), the interaction prompt and crosshair at the aim
//! point, under it the ring of an item being used, and low in the middle
//! the shifter and the driving readout of a vehicle being driven.
//!
//! Each group reads one resource; [`feed`] is the only place that looks
//! at the camera, the clock and the weather to keep those current.
//! [`visibility`] decides which groups show and how strongly. The groups
//! are built at the HUD's scale ([`HudLayout`]) and built again when it
//! changes, so text is always set at its real size.

pub mod aim;
pub mod body;
pub mod compass;
pub mod drive;
mod feed;
mod map_sheet;
pub mod minimap;
pub mod parts;
pub mod selector;
pub mod status;
pub mod visibility;
pub mod weapon;

use bevy::prelude::*;

use crate::{
    core::Settings,
    ui::theme::{color, metric},
};
use visibility::{HudGroup, HudShown};

/// Z layer for HUD roots; leave room above it for menus.
pub const HUD_Z: i32 = 10;

/// Fill and line strengths with high contrast on.
const CONTRAST_FILL_ALPHA: f32 = 0.66;
const CONTRAST_LINE_ALPHA: f32 = 0.9;
const CONTRAST_DIM_ALPHA: f32 = 0.7;

/// The order of the HUD's work in a frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HudSystems {
    /// Takes the scale from the settings; decides what shows.
    Decide,
    /// Builds the groups (again, when the layout changed).
    Build,
    /// Writes values into the groups.
    Fill,
    /// Colours everything at its group's strength.
    Paint,
}

/// Root node of a HUD group.
#[derive(Component)]
pub struct HudRoot(pub HudGroup);

/// Set while something covers the whole view (the Gear screen): no group
/// of the HUD is drawn.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HudHidden(pub bool);

/// How the HUD is built: its scale, and whether its panels and dim marks
/// are drawn stronger (the high contrast setting).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct HudLayout {
    pub scale: f32,
    pub contrast: bool,
}

impl Default for HudLayout {
    fn default() -> Self {
        Self {
            scale: 1.0,
            contrast: false,
        }
    }
}

impl HudLayout {
    /// A length of the 100% design, at the HUD's scale.
    pub fn px(&self, length: f32) -> Val {
        px(length * self.scale)
    }

    pub fn len(&self, length: f32) -> f32 {
        length * self.scale
    }

    /// The fill of a HUD panel.
    pub fn fill(&self) -> Color {
        color::VOID.with_alpha(if self.contrast {
            CONTRAST_FILL_ALPHA
        } else {
            metric::HUD_FILL_ALPHA
        })
    }

    /// The hairlines of a HUD panel.
    pub fn line(&self) -> Color {
        color::STEEL.with_alpha(if self.contrast {
            CONTRAST_LINE_ALPHA
        } else {
            metric::HUD_LINE_ALPHA
        })
    }

    /// Strength of what is present but inactive or empty.
    pub fn dim(&self) -> f32 {
        if self.contrast {
            CONTRAST_DIM_ALPHA
        } else {
            metric::HUD_DIM_ALPHA
        }
    }
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudLayout>()
            .init_resource::<HudHidden>()
            .configure_sets(
                Update,
                (
                    HudSystems::Decide,
                    HudSystems::Build,
                    HudSystems::Fill,
                    HudSystems::Paint,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    (lay_out, visibility::decide).in_set(HudSystems::Decide),
                    (show_roots, visibility::paint)
                        .chain()
                        .in_set(HudSystems::Paint),
                ),
            )
            .add_plugins((
                compass::CompassPlugin,
                status::StatusPlugin,
                minimap::MinimapPlugin,
                weapon::WeaponPlugin,
                aim::AimPlugin,
                selector::SelectorPlugin,
                parts::PartsPlugin,
                body::BodyPlugin,
                drive::DrivePlugin,
            ));
        visibility::build(app);
        feed::build(app);
    }
}

/// True when the groups are to be built: at the start, and when the
/// layout changed.
pub fn rebuild(layout: Res<HudLayout>) -> bool {
    layout.is_changed()
}

/// Follows the settings; a new layout takes the old groups down.
fn lay_out(
    settings: Res<Settings>,
    mut layout: ResMut<HudLayout>,
    roots: Query<Entity, With<HudRoot>>,
    mut commands: Commands,
) {
    let wanted = HudLayout {
        scale: settings.interface.hud_scale.clamp(0.5, 2.0),
        contrast: settings.interface.high_contrast_icons,
    };
    if *layout == wanted {
        return;
    }
    *layout = wanted;
    for root in &roots {
        commands.entity(root).despawn();
    }
}

/// A group that does not show at all is not drawn (nor laid over the
/// pointer).
fn show_roots(
    shown: Res<HudShown>,
    hidden: Res<HudHidden>,
    mut roots: Query<(&HudRoot, &mut Visibility)>,
) {
    for (root, mut visibility) in &mut roots {
        visibility.set_if_neq(if shown.of(root.0) > 0.0 && !hidden.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}
