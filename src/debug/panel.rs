/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The debug panel: one Dear ImGui window under one key, with a tab for
//! each category's panel (weather, character, items, vitals, vehicle,
//! weapon). This module draws the window and its row of tabs; each
//! category draws what is under its own tab, from its own `debug`
//! module, with [`tab`], in a system in [`PanelSystems::Tabs`].
//!
//! [`OpenPanel`] is the tab that shows, and `None` while the window is
//! shut. While it is open the pointer is the panel's (`input::cursor`).

use bevy::prelude::*;
use bevy_mod_imgui::{ImguiContext, ImguiPlugin};
use imgui::{Condition, TabBarFlags, TabItem, TabItemFlags, Ui};

use crate::input::{Actions, KeysTaken, OpenPanel};

/// The window's name. A category's system that begins a window of this
/// name again in the same frame adds to it.
const WINDOW: &str = "Debug";

/// The tabs, in the order they stand in.
const TABS: [(OpenPanel, &str); 6] = [
    (OpenPanel::Weather, "Weather"),
    (OpenPanel::Character, "Character"),
    (OpenPanel::Spawn, "Items"),
    (OpenPanel::Vitals, "Vitals"),
    (OpenPanel::Vehicle, "Vehicle"),
    (OpenPanel::Weapon, "Weapon"),
];

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PanelSystems {
    /// The window and its tabs are drawn, and [`OpenPanel`] is set.
    Shell,
    /// The categories draw under their tabs.
    Tabs,
}

pub(super) fn build(app: &mut App) {
    app.add_plugins(ImguiPlugin {
        // Nothing is written beside the game: the window opens where
        // it is put below.
        ini_filename: None,
        font_size: 15.0,
        ..default()
    })
    .configure_sets(Update, (PanelSystems::Shell, PanelSystems::Tabs).chain())
    .add_systems(Update, shell.in_set(PanelSystems::Shell));
}

/// Opens and shuts the window on its key, and draws it with its tabs.
/// A tab that something else has asked for (a run that starts with a
/// panel open, by its environment variable) is turned to.
fn shell(
    actions: Res<Actions>,
    mut open: ResMut<OpenPanel>,
    mut typing: ResMut<KeysTaken>,
    mut context: NonSendMut<ImguiContext>,
    (mut drawn, mut last): (Local<OpenPanel>, Local<OpenPanel>),
) {
    let mut wanted = *open;
    if actions.toggle_debug_panel {
        wanted = match wanted {
            // Back at the tab it was shut on.
            OpenPanel::None if *last == OpenPanel::None => TABS[0].0,
            OpenPanel::None => *last,
            _ => OpenPanel::None,
        };
    }
    if wanted != OpenPanel::None {
        // Not the tab that was drawn last: it is turned to.
        let turn_to = (wanted != *drawn).then_some(wanted);
        let ui: &Ui = context.ui();
        let mut shown = true;
        ui.window(WINDOW)
            .opened(&mut shown)
            .position([16.0, 72.0], Condition::FirstUseEver)
            .size([620.0, 760.0], Condition::FirstUseEver)
            .build(|| {
                // More tabs than fit are scrolled through.
                let flags = TabBarFlags::FITTING_POLICY_SCROLL | TabBarFlags::TAB_LIST_POPUP_BUTTON;
                if let Some(_bar) = ui.tab_bar_with_flags("tabs", flags) {
                    for (tab, name) in TABS {
                        let flags = if turn_to == Some(tab) {
                            TabItemFlags::SET_SELECTED
                        } else {
                            TabItemFlags::empty()
                        };
                        if let Some(_item) = TabItem::new(name).flags(flags).begin(ui) {
                            wanted = tab;
                        }
                    }
                }
            });
        // The tab that is turned to shows from the next frame.
        if let Some(tab) = turn_to {
            wanted = tab;
        }
        if !shown {
            wanted = OpenPanel::None;
        }
    }
    if wanted != OpenPanel::None {
        *last = wanted;
    }
    *drawn = wanted;
    // A text field that is being typed in has the keys (as of the frame
    // before, which is when the field was drawn).
    let taken = wanted != OpenPanel::None && context.ui().io().want_text_input;
    if typing.0 != taken {
        typing.0 = taken;
    }
    if *open != wanted {
        *open = wanted;
    }
}

/// Draws under `which` tab while it shows: `draw` is given the window to
/// put its widgets in. For a system in [`PanelSystems::Tabs`].
pub fn tab(context: &mut ImguiContext, open: &OpenPanel, which: OpenPanel, draw: impl FnOnce(&Ui)) {
    if *open != which {
        return;
    }
    let ui: &Ui = context.ui();
    ui.window(WINDOW).build(|| {
        ui.child_window("tab").build(|| draw(ui));
    });
}
