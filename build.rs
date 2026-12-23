/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Puts the Wormwood icon into the Windows executable, so Explorer, the
//! taskbar and shortcuts show it. The window's own icon is set at run time
//! (`src/app/icon.rs`).

/// The icon of the logo kit: 16 to 256 px frames.
const ICON: &str = "assets/ui/textures/logo/wormwood.ico";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // A checkout without Git LFS has a pointer file where the icon is: the
    // game still builds, without its icon.
    let mut resource = winresource::WindowsResource::new();
    // The name Windows shows for the program (Task Manager, the taskbar).
    resource
        .set_icon(ICON)
        .set("ProductName", "Wormwood")
        .set("FileDescription", "Wormwood");
    if let Err(err) = resource.compile() {
        println!("cargo:warning=the executable has no icon: {ICON}: {err}");
    }
}
