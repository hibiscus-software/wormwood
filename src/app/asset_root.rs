/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Finds the `assets/` folder when the exe is started directly.
//!
//! Bevy reads assets from `BEVY_ASSET_ROOT`, then `CARGO_MANIFEST_DIR`, then
//! the exe's own folder. A build in `target/release` has no `assets/` beside
//! it, so a double-clicked exe would load no shaders, fonts or settings.

use std::{env, path::PathBuf};

const ROOT_VAR: &str = "BEVY_ASSET_ROOT";

/// Points `BEVY_ASSET_ROOT` at the nearest folder above the exe that holds
/// `assets/`, unless the root is already set or `assets/` sits beside the exe.
///
/// Call first thing in `main`, before any thread starts.
pub fn locate() {
    if env::var_os(ROOT_VAR).is_some() || env::var_os("CARGO_MANIFEST_DIR").is_some() {
        return;
    }
    let Some(root) = find_root() else {
        return;
    };
    // SAFETY: called at the top of `main` while the process has one thread.
    unsafe { env::set_var(ROOT_VAR, root) };
}

fn find_root() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    if exe_dir.join("assets").is_dir() {
        return None;
    }
    exe_dir
        .ancestors()
        .skip(1)
        .find(|dir| dir.join("assets").is_dir())
        .map(ToOwned::to_owned)
}
