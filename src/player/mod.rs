/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The player: kinematic capsule controller, the stance it holds, the body
//! that stands in it and the first-person / free-fly camera rig. Every
//! size (capsule, eye height) is measured from the body's skeleton or read
//! from `assets/data/movement.ron`.

mod body;
mod camera;
pub mod carry;
mod controller;
pub mod interact;
mod lean;
mod locomotion;
mod movement;
pub mod rounds;
pub mod seat;
mod stance;
#[cfg(test)]
mod tests;
pub mod vitals;
pub mod weapon;

use avian3d::prelude::*;
use bevy::{ecs::schedule::ScheduleConfigs, ecs::system::ScheduleSystem, prelude::*};

use crate::{
    app::AppState,
    character::{animation::AnimationStages, skeleton::BodyMeasurements},
    core::Settings,
    input::InputOverrideSystems,
    physics::GameLayer,
    render::MainCamera,
    world::{
        map::SpawnPoint,
        terrain::{CollisionObserver, Heightmap},
    },
};

pub use body::{PlayerCharacter, PlayerMeasured, measured};
pub use camera::{CameraMode, Eye, PlayerCamera, PlayerLook};
pub use controller::{BodyShape, CharacterState, Form};
pub use lean::Lean;
pub use locomotion::{
    Locomotion,
    state::{Footstep, LocomotionState},
};
pub use movement::{Movement, SIGHT_OFFSET_MOST};
pub use stance::{Facing, Lie, Posture, Stance, body_rotation};

/// Marks the player. Its transform is the point under its feet; its
/// [`BodyMeasurements`] are those of the body standing there.
#[derive(Component, Debug)]
#[require(
    RigidBody::Kinematic,
    CustomPositionIntegration,
    TransformInterpolation,
    CollisionObserver = CollisionObserver::PLAYER
)]
pub struct Player;

/// Set by a debug tool that presses the player's keys itself while the
/// camera is free of the body (`debug::film`): the body obeys the keys
/// all the same.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct Puppet(pub bool);

/// True when the keys move the player: looking out of its eyes, or driven
/// by a debug tool.
pub fn in_control(mode: CameraMode, puppet: Puppet) -> bool {
    mode == CameraMode::FirstPerson || puppet.0
}

/// The player's fixed step: every system that moves the body.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlayerStep;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        vitals::panel(app);
        body::build(app);
        let movement = Movement::load();
        app.insert_resource(movement.pose)
            .insert_resource(movement)
            .insert_resource(interact::InteractTuning::load())
            .insert_resource(vitals::VitalsRules::load())
            .init_resource::<vitals::Chance>()
            .add_message::<vitals::using::UseItem>()
            .add_message::<vitals::using::UseSaid>()
            .add_message::<rounds::HandleRounds>()
            .add_message::<interact::OpenGear>()
            .add_message::<carry::CarryStarted>()
            .add_message::<carry::CarryEnded>()
            .init_resource::<CameraMode>()
            .init_resource::<PlayerLook>()
            .init_resource::<Puppet>()
            .add_message::<Footstep>()
            .add_systems(OnEnter(AppState::InGame), spawn_player)
            .add_systems(
                PreUpdate,
                (stance::intent, locomotion::intent, lean::intent)
                    .after(InputOverrideSystems)
                    .run_if(in_state(AppState::InGame))
                    .run_if(seat::on_foot),
            )
            .add_systems(
                Update,
                (
                    camera::toggle_free_fly,
                    // In a seat the mouse is the seat's, unless the
                    // camera flies free.
                    camera::mouse_look.run_if(mouse_is_the_views),
                    stance::turn.run_if(seat::on_foot),
                    lean::update.run_if(seat::on_foot),
                    camera::free_fly,
                    camera::see_own_head,
                )
                    .chain()
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                PostUpdate,
                (
                    camera::place_eye.run_if(seat::on_foot),
                    (seat::follow, seat::view, seat::orbit::orbit).chain(),
                )
                    .in_set(AnimationStages::Camera)
                    .run_if(in_state(AppState::InGame)),
            )
            // The eye is found once the feet are placed, and a weapon at
            // the eye is placed from it before the hands are solved.
            .add_systems(
                PostUpdate,
                (camera::find_eye, weapon::view)
                    .chain()
                    .in_set(AnimationStages::Ik)
                    .after(crate::character::ik::IkSystems::Feet)
                    .before(crate::weapon::held::HeldPlaced)
                    .run_if(in_state(AppState::InGame))
                    .run_if(seat::on_foot),
            )
            .add_systems(
                Update,
                (
                    seat::advance,
                    seat::at_the_wheel.before(crate::vehicle::controls::DriveSystems),
                    seat::follow,
                    seat::orbit::toggle,
                    seat::look,
                    seat::fov,
                )
                    .chain()
                    .before(interact::pose)
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                Update,
                (
                    locomotion::state::publish,
                    interact::pose.before(crate::inventory::world::WorldItemSystems),
                    (
                        (interact::look_for, interact::vehicles::look_at),
                        interact::forget,
                        interact::choose,
                        interact::press,
                        interact::pick_up,
                        interact::show_pick_up,
                        interact::work::carry_on,
                        (carry::follow, carry::hold).chain(),
                    )
                        .chain()
                        .after(crate::inventory::world::WorldItemSystems),
                )
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                Update,
                (
                    vitals::land_hard,
                    vitals::using::treat,
                    rounds::handle,
                    vitals::using::work,
                    vitals::weigh,
                    vitals::need,
                    vitals::die,
                    vitals::limit,
                )
                    .chain()
                    .run_if(in_state(AppState::InGame)),
            )
            // What a shot does to the look and the camera, once the
            // recoil has been worked out for the frame.
            .add_systems(
                Update,
                (weapon::recoil, weapon::sway)
                    .chain()
                    .after(crate::weapon::recoil::RecoilSystems)
                    .after(weapon::state::tell)
                    .run_if(in_state(AppState::InGame)),
            )
            // The weapons' keys, after what else the hands are at this
            // frame is known.
            .add_systems(
                Update,
                (
                    weapon::handle,
                    weapon::play_way,
                    weapon::aim,
                    weapon::charge,
                    weapon::reload::reload,
                    weapon::trigger,
                    weapon::work_parts,
                    weapon::select,
                    weapon::show,
                    weapon::state::tell,
                )
                    .chain()
                    .after(carry::hold)
                    .after(vitals::using::work)
                    .before(crate::weapon::held::HeldSystems)
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                Update,
                weapon::stoppage::say.run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                PostUpdate,
                locomotion::state::footsteps
                    .after(AnimationStages::Drive)
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(Update, camera::follow_fov)
            .add_systems(
                FixedUpdate,
                fixed_systems()
                    .run_if(in_state(AppState::InGame))
                    .run_if(seat::on_foot),
            );
    }
}

/// True when the mouse turns the player's own view: on foot, or with the
/// camera flying free.
fn mouse_is_the_views(
    mode: Res<CameraMode>,
    seated: Query<(), (With<Player>, With<seat::Seated>)>,
) -> bool {
    *mode == CameraMode::FreeFly || seated.is_empty()
}

/// The player's fixed step, in order: feel for the ground, take the shape
/// of the stance, turn the keys into velocity, move, push what was run
/// into.
fn fixed_systems() -> ScheduleConfigs<ScheduleSystem> {
    (
        controller::detect_ground,
        stance::update,
        locomotion::drive,
        controller::move_and_slide,
        controller::push_dynamic_bodies,
    )
        .chain()
        .in_set(PlayerStep)
}

/// The player's physics body, standing with its feet at `feet`: a capsule
/// as tall as the body measured, of the radius every body has, until the
/// stance changes it.
pub fn player_body(
    feet: Vec3,
    measurements: &BodyMeasurements,
    movement: &Movement,
) -> impl Bundle {
    let shape = BodyShape::new(
        movement,
        measurements,
        Form::Upright {
            height: movement.capsule_height(measurements, 0.0),
        },
    );
    (
        Player,
        Name::new("Player"),
        *measurements,
        shape.collider(),
        shape,
        GameLayer::player(),
        CharacterState::default(),
        (
            Stance::default(),
            Posture::default(),
            Facing::default(),
            Lie::default(),
            Eye::default(),
            Locomotion::default(),
            Lean::default(),
            LocomotionState::default(),
            vitals::Limits::default(),
            carry::Carrying::default(),
            weapon::WeaponHands::default(),
        ),
        Transform::from_translation(feet),
        Visibility::default(),
    )
}

#[allow(clippy::too_many_arguments)]
fn spawn_player(
    mut commands: Commands,
    (heightmap, spawn): (Res<Heightmap>, Res<SpawnPoint>),
    settings: Res<Settings>,
    character: Res<PlayerCharacter>,
    measured: Res<PlayerMeasured>,
    movement: Res<Movement>,
    look: Res<PlayerLook>,
    mode: Res<CameraMode>,
    health: Res<crate::character::health::HealthRules>,
    vitals: Res<vitals::VitalsRules>,
) {
    let _span = crate::core::profile::span("player::spawn_player");
    let measurements = &measured.0;
    let at = spawn.0;
    let feet = Vec3::new(at.x, heightmap.height_at(at.x, at.y) + 0.05, at.y);
    let player = commands
        .spawn((
            player_body(feet, measurements, &movement),
            interact::holder(),
            crate::character::health::Health::full(&health),
            vitals::needs::Vitals::full(vitals.needs()),
            vitals::needs::Boosts::default(),
            vitals::using::Effects::default(),
            vitals::using::Using::default(),
            rounds::Handling::default(),
            vitals::load::Burden::none(&vitals.load),
        ))
        .id();
    commands.spawn((body::player_character(&character.0, *look), ChildOf(player)));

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
        // `camera::place_eye` puts it at the eye point every frame.
        Transform::from_translation(measurements.eye),
        ChildOf(player),
    ));
}
