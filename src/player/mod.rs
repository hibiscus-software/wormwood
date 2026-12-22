/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The player: kinematic capsule controller, the body that stands in it
//! and the first-person / free-fly camera rig. Every size (capsule, eye
//! height) is measured from the body's skeleton or read from
//! `assets/data/movement.ron`.

mod body;
mod camera;
mod controller;
mod movement;
#[cfg(test)]
mod tests;

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    app::AppState, character::skeleton::BodyMeasurements, core::Settings, physics::GameLayer,
    render::MainCamera, world::terrain::Heightmap,
};

pub use body::{PlayerCharacter, PlayerMeasured, measured};
pub use camera::{CameraMode, PlayerCamera, PlayerLook};
pub use controller::{CharacterMotor, CharacterState};
pub use movement::Movement;

/// Marks the player: the controller's capsule. Its [`BodyMeasurements`]
/// are those of the body standing in it.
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
        body::build(app);
        app.insert_resource(Movement::load())
            .init_resource::<CameraMode>()
            .init_resource::<PlayerLook>()
            .add_systems(OnEnter(AppState::InGame), spawn_player)
            .add_systems(
                Update,
                (
                    camera::toggle_free_fly,
                    camera::mouse_look,
                    camera::free_fly,
                    camera::place_eye,
                    camera::see_own_head,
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

/// The player's physics body, standing with its feet at `feet`: a capsule
/// as tall as the body measured, of the radius every body has.
pub fn player_body(
    feet: Vec3,
    measurements: &BodyMeasurements,
    movement: &Movement,
) -> impl Bundle {
    let (radius, segment) = movement.capsule(measurements);
    (
        Player,
        Name::new("Player"),
        *measurements,
        Collider::capsule(radius, segment),
        GameLayer::player(),
        controller::ground_probe(radius, segment),
        CharacterMotor::new(movement),
        CharacterState::default(),
        Transform::from_translation(feet - body::feet_offset(measurements)),
        Visibility::default(),
    )
}

#[allow(clippy::too_many_arguments)]
fn spawn_player(
    mut commands: Commands,
    heightmap: Res<Heightmap>,
    settings: Res<Settings>,
    character: Res<PlayerCharacter>,
    measured: Res<PlayerMeasured>,
    movement: Res<Movement>,
    look: Res<PlayerLook>,
    mode: Res<CameraMode>,
) {
    let _span = crate::core::profile::span("player::spawn_player");
    let measurements = &measured.0;
    let feet = Vec3::new(0.0, heightmap.height_at(0.0, 0.0) + 0.05, 0.0);
    let player = commands
        .spawn(player_body(feet, measurements, &movement))
        .id();
    commands.spawn((
        body::player_character(&character.0, measurements, *look),
        ChildOf(player),
    ));

    commands.spawn((
        MainCamera,
        PlayerCamera,
        Name::new("Main camera"),
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: settings.video.fov_degrees.to_radians(),
            near: camera::NEAR_PLANE,
            ..default()
        }),
        camera::layers(*mode),
        Transform::from_translation(camera::eye_offset(measurements, *look)),
        ChildOf(player),
    ));
}
