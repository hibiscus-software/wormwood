/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Items and where they are: definitions, instances, storage, placement
//! and the list of actions. No screen and no player in here; whoever
//! carries things (the player now, others later) uses it the same way.

pub mod actions;
pub mod ammo;
mod debug;
pub mod defs;
pub mod fitting;
pub mod instance;
pub mod modding;
pub mod model;
pub mod placement;
pub mod scene;
pub mod storage;
pub mod world;

#[cfg(test)]
mod tests;

use bevy::prelude::*;

pub use defs::Definitions;
pub use instance::Items;

pub struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    fn build(&self, app: &mut App) {
        let defs = Definitions::load();
        app.insert_resource(fitting::Builds::load(&defs))
            .insert_resource(defs)
            .init_resource::<Items>();
        scene::build(app);
        model::build(app);
        world::build(app);
        debug::build(app);
    }
}
