/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The five readiness checks of the world loading screen, read from the
//! world as it is this frame
//! (docs/decisions/0025-menus-loading-presence.md, "The five checks").

use avian3d::prelude::Collider;
use bevy::{ecs::system::SystemParam, prelude::*};

use crate::{
    app::AppState,
    character::model::{Assembled, Character},
    core::loading::{Need, RequiredAssets},
    player::{Player, PlayerMeasured},
    render::{MainCamera, RenderProgress},
    ui::menus::loader::Ready,
    world::{
        terrain::{ChunkLevels, Heightmap, TerrainChunk, TerrainCollider, TerrainTiles},
        vegetation::placement::StandCells,
    },
};

/// Frames the renderer must draw, with every check before it passed and
/// no pipeline left to compile, before the world counts as on screen.
///
/// More than one because the renderer's news is a frame old, and a
/// pipeline is only asked for in the frame that first draws something
/// with it: a frame to draw what has just loaded, one to hear of the
/// pipelines that asked for, one to see them done.
pub(super) const QUIET_FRAMES: u64 = 3;

/// How far under the ground the player's feet may be and still count as
/// on it, metres.
const SUNK: f32 = 0.01;

/// Everything the checks look at.
#[derive(SystemParam)]
pub(super) struct World<'w, 's> {
    app: Res<'w, State<AppState>>,
    heightmap: Option<Res<'w, Heightmap>>,
    measured: Option<Res<'w, PlayerMeasured>>,
    required: Res<'w, RequiredAssets>,
    meshes: Res<'w, Assets<Mesh>>,
    chunks: Query<'w, 's, (&'static Mesh3d, &'static ChunkLevels), With<TerrainChunk>>,
    colliders: Query<'w, 's, (), (With<TerrainCollider>, With<Collider>)>,
    tiles: Option<Res<'w, TerrainTiles>>,
    players: Query<'w, 's, (Entity, &'static Transform), With<Player>>,
    bodies: Query<'w, 's, (&'static ChildOf, Has<Assembled>), With<Character>>,
    cameras: Query<'w, 's, &'static Camera, With<MainCamera>>,
    progress: Res<'w, RenderProgress>,
    stand: Option<Res<'w, StandCells>>,
}

impl World<'_, '_> {
    /// The files the world has asked for.
    pub fn required(&self) -> &RequiredAssets {
        &self.required
    }

    /// The world has been generated and entered: the heightmap is there,
    /// the player's body has been measured, and the plants, the player and
    /// the camera have been spawned on entering the game.
    pub fn entered(&self) -> bool {
        self.heightmap.is_some() && self.measured.is_some() && *self.app.get() == AppState::InGame
    }

    /// The ground can be stood on and seen: every chunk has its mesh, at
    /// the level of detail its distance asks for, the heightfield
    /// collider is there, and the ground's and the grass's maps have
    /// loaded.
    fn terrain(&self) -> bool {
        !self.chunks.is_empty()
            && self
                .chunks
                .iter()
                .all(|(mesh, levels)| self.meshes.contains(&mesh.0) && levels.settled())
            && !self.colliders.is_empty()
            && self.tiles.as_ref().is_none_or(|tiles| tiles.settled())
            && self.required.ready(Need::Terrain)
    }

    /// Every file the world asked for has loaded (or failed, or is no
    /// longer wanted): plants, bodies, clips, the sky's maps, sound. The
    /// plants ask for theirs as they are stood round the player, so those
    /// have to stand first.
    fn objects(&self) -> bool {
        self.stand.as_ref().is_none_or(|stand| stand.settled()) && self.required.all_ready()
    }

    /// The player stands on the ground, in a body that has been put
    /// together, and a camera is drawing the world.
    fn player(&self) -> bool {
        let Some(heightmap) = &self.heightmap else {
            return false;
        };
        let Ok((player, at)) = self.players.single() else {
            return false;
        };
        let at = at.translation;
        // The body the player was given has been put together. (A debug
        // run may have taken the body away; one whose files did not load
        // is never put together, and the game has always gone on so.)
        let embodied = self
            .bodies
            .iter()
            .filter(|(body, _)| body.parent() == player)
            .all(|(_, assembled)| assembled)
            || self.required.any_failed();
        on_ground(at.y, heightmap.height_at(at.x, at.z))
            && embodied
            && self.cameras.iter().any(|camera| camera.is_active)
    }

    /// What is ready this frame. `quiet_since` is kept by the caller
    /// between frames: the count of drawn frames at which everything else
    /// was first ready with no pipeline waiting.
    pub fn ready(&self, quiet_since: &mut Option<u64>) -> Ready {
        let world_data = self.entered();
        let terrain_and_collision = world_data && self.terrain();
        let required_objects = world_data && self.objects();
        let player_and_camera = world_data && self.player();
        let quiet = terrain_and_collision
            && required_objects
            && player_and_camera
            && self.progress.waiting == 0;
        let frames = self.progress.frames;
        *quiet_since = quiet.then(|| quiet_since.unwrap_or(frames));
        Ready {
            world_data,
            terrain_and_collision,
            required_objects,
            player_and_camera,
            first_world_frame: drawn_quietly(*quiet_since, frames),
            ..default()
        }
    }

    /// The renderer's news, for the log.
    pub fn progress(&self) -> RenderProgress {
        *self.progress
    }
}

fn on_ground(feet: f32, ground: f32) -> bool {
    feet >= ground - SUNK
}

/// Whether enough frames have been drawn since the world went quiet.
fn drawn_quietly(quiet_since: Option<u64>, frames: u64) -> bool {
    quiet_since.is_some_and(|since| frames >= since + QUIET_FRAMES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_world_frame_needs_quiet_frames_drawn() {
        assert!(!drawn_quietly(None, 1_000));
        assert!(!drawn_quietly(Some(40), 40));
        assert!(!drawn_quietly(Some(40), 40 + QUIET_FRAMES - 1));
        assert!(drawn_quietly(Some(40), 40 + QUIET_FRAMES));
    }

    #[test]
    fn feet_must_not_be_under_the_ground() {
        assert!(on_ground(12.05, 12.0));
        assert!(on_ground(12.0, 12.0));
        assert!(!on_ground(11.9, 12.0));
    }
}
