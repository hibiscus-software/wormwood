/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the Modding window tells the rest of the game (handoff W2). The
//! window is the Gear screen's (`ui::gear::modding`) and the rules are
//! the inventory's (`inventory::modding`); these are written as things
//! happen there, for whatever hangs on them: sounds (W7) first. Nothing
//! reads them yet. A part that is folded or raised from the window is
//! told as it is from anywhere, by [`super::WeaponPartMoved`].

use bevy::prelude::*;

use crate::inventory::instance::ItemId;

/// The window was opened on a weapon, or on a loose part that takes
/// parts.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ModdingOpened {
    pub weapon: ItemId,
}

/// The window was closed, by the player or because the weapon went out
/// of reach.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ModdingClosed {
    pub weapon: ItemId,
}

/// A part went on.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct PartFitted {
    pub weapon: ItemId,
    /// The slot's name: "Muzzle".
    pub slot: String,
    pub part: ItemId,
}

/// A part came off, with all that was fitted to it. A part changed for
/// another is told as one of these and a [`PartFitted`].
#[derive(Message, Clone, Debug, PartialEq)]
pub struct PartRemoved {
    pub weapon: ItemId,
    pub slot: String,
    pub part: ItemId,
}

/// A change was asked for and refused, with what the window said.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct ModdingRefused {
    pub weapon: ItemId,
    pub reason: String,
}

pub(super) fn build(app: &mut App) {
    app.add_message::<ModdingOpened>()
        .add_message::<ModdingClosed>()
        .add_message::<PartFitted>()
        .add_message::<PartRemoved>()
        .add_message::<ModdingRefused>();
}
