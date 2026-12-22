/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The player: kinematic capsule controller and first-person / free-fly
//! camera rig.

mod camera;
mod controller;
#[cfg(test)]
mod tests;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    app::AppState, core::Settings, physics::GameLayer, render::MainCamera,
    world::terrain::Heightmap,
};

pub use camera::{CameraMode, PlayerCamera, PlayerLook};
pub use controller::{CharacterMotor, CharacterState};

/// Capsule radius in metres.
pub const PLAYER_RADIUS: f32 = 0.35;
/// Total capsule height in metres.
pub const PLAYER_HEIGHT: f32 = 1.8;
/// Eye height above the feet.
pub const EYE_HEIGHT: f32 = 1.65;

/// Marks the player's body.
#[derive(Component, Debug)]
#[require(
    RigidBody::Kinematic,
    CustomPositionIntegration,
    TransformInterpolation
)]
pub struct Player;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraMode>()
            .init_resource::<PlayerLook>()
            .add_systems(OnEnter(AppState::InGame), spawn_player)
            .add_systems(
                Update,
                (
                    camera::toggle_free_fly,
                    camera::mouse_look,
                    camera::free_fly,
                )
                    .chain()
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                Update,
                camera::follow_fov.run_if(resource_changed::<Settings>),
            )
            .add_systems(
                FixedUpdate,
                controller::systems().run_if(in_state(AppState::InGame)),
            );
    }
}

/// The player's physics body, standing with its feet at `feet`.
pub fn player_body(feet: Vec3) -> impl Bundle {
    let segment = PLAYER_HEIGHT - 2.0 * PLAYER_RADIUS;
    (
        Player,
        Name::new("Player"),
        Collider::capsule(PLAYER_RADIUS, segment),
        GameLayer::player(),
        controller::ground_probe(PLAYER_RADIUS, segment),
        CharacterMotor::default(),
        CharacterState::default(),
        Transform::from_translation(feet + Vec3::Y * PLAYER_HEIGHT * 0.5),
        Visibility::default(),
    )
}

fn spawn_player(mut commands: Commands, heightmap: Res<Heightmap>, settings: Res<Settings>) {
    let _span = crate::core::profile::span("player::spawn_player");
    let feet = Vec3::new(0.0, heightmap.height_at(0.0, 0.0) + 0.05, 0.0);
    let player = commands.spawn(player_body(feet)).id();

    commands.spawn((
        MainCamera,
        PlayerCamera,
        Name::new("Main camera"),
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: settings.video.fov_degrees.to_radians(),
            near: 0.05,
            ..default()
        }),
        Transform::from_translation(camera::eye_offset()),
        ChildOf(player),
    ));
}
