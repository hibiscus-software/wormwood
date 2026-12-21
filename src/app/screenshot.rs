/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Screenshots: F12 saves the window as it is on screen (the HUD and any
//! open menu included) as a PNG in a `Wormwood` folder inside the user's
//! Pictures folder, named by the local date and time.

use std::path::{Path, PathBuf};

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};
use chrono::{DateTime, Local, TimeZone};

use crate::input::KeyBindings;

/// The folder inside the user's Pictures folder.
const FOLDER: &str = "Wormwood";

pub(super) fn build(app: &mut App) {
    app.add_systems(Update, take);
}

/// Where screenshots go: `Pictures/Wormwood`, wherever the system keeps
/// the user's pictures (it may be redirected, to a cloud folder for one).
/// None if the system knows neither that folder nor a home folder.
fn folder() -> Option<PathBuf> {
    dirs::picture_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Pictures")))
        .map(|pictures| pictures.join(FOLDER))
}

/// The file for a screenshot taken at `now`: `Wormwood 2026-10-15
/// 13.04.59.png`, with ` (2)`, ` (3)` and so on after the time if that
/// name is `taken` (several in one second).
fn file_name<Tz: TimeZone>(now: &DateTime<Tz>, taken: impl Fn(&str) -> bool) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let stamp = now.format("%Y-%m-%d %H.%M.%S");
    let first = format!("{FOLDER} {stamp}.png");
    if !taken(&first) {
        return first;
    }
    (2..)
        .map(|copy| format!("{FOLDER} {stamp} ({copy}).png"))
        .find(|name| !taken(name))
        .expect("an unused number exists")
}

fn take(mut commands: Commands, keys: Res<ButtonInput<KeyCode>>, bindings: Res<KeyBindings>) {
    if !keys.just_pressed(bindings.screenshot) {
        return;
    }
    let Some(folder) = folder() else {
        warn!("screenshot not taken: no Pictures folder is known for this user");
        return;
    };
    if let Err(err) = std::fs::create_dir_all(&folder) {
        warn!(
            "screenshot not taken: cannot create {}: {err}",
            folder.display()
        );
        return;
    }
    let name = file_name(&Local::now(), |name| folder.join(name).exists());
    let path = folder.join(name);
    let saved = path.clone();
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path))
        .observe(move |_: On<ScreenshotCaptured>| report(&saved));
}

fn report(path: &Path) {
    info!("screenshot: {}", path.display());
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    #[test]
    fn names_carry_the_time_and_never_collide() {
        let now = Utc.with_ymd_and_hms(2026, 10, 15, 13, 4, 59).unwrap();
        assert_eq!(
            file_name(&now, |_| false),
            "Wormwood 2026-10-15 13.04.59.png"
        );
        let taken = [
            "Wormwood 2026-10-15 13.04.59.png",
            "Wormwood 2026-10-15 13.04.59 (2).png",
        ];
        assert_eq!(
            file_name(&now, |name| taken.contains(&name)),
            "Wormwood 2026-10-15 13.04.59 (3).png"
        );
    }

    #[test]
    fn the_folder_is_inside_pictures() {
        let folder = folder().expect("a Pictures folder on the test machine");
        assert!(folder.ends_with(FOLDER));
        assert!(folder.parent().is_some_and(|parent| parent != folder));
    }
}
