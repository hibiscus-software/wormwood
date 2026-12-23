/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! `WORMWOOD_CAPTURE_LOADING=<folder>` saves a picture of the window every
//! few frames from the first until play begins, as `<folder>/NNNN.png`:
//! the boot field and the loading screen, which a capture run
//! (`WORMWOOD_CAPTURE`) never sees because it waits for play.

use std::path::PathBuf;

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};

use crate::app::Play;

const ENV_VAR: &str = "WORMWOOD_CAPTURE_LOADING";
/// A picture is taken every this many frames.
const EVERY: u32 = 4;

#[derive(Resource)]
struct Pictures {
    folder: PathBuf,
    frame: u32,
}

pub(super) fn build(app: &mut App) {
    let Some(folder) = std::env::var_os(ENV_VAR) else {
        return;
    };
    app.insert_resource(Pictures {
        folder: PathBuf::from(folder),
        frame: 0,
    })
    .add_systems(Last, picture);
}

fn picture(mut commands: Commands, mut pictures: ResMut<Pictures>, play: Play) {
    if play.begun() {
        return;
    }
    pictures.frame += 1;
    if !pictures.frame.is_multiple_of(EVERY) {
        return;
    }
    let path = pictures.folder.join(format!("{:04}.png", pictures.frame));
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path));
}
