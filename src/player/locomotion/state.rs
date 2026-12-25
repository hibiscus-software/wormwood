/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the rest of the game may know about how the player is moving:
//! [`LocomotionState`], written once a frame, and a [`Footstep`] each
//! time a foot comes down. Footstep sound and stage 12 read these; nothing
//! here makes a sound.
//!
//! The steps are the animation's: each stride clip is marked where its
//! feet come down (`footfalls` in the clip manifest), the animation driver
//! says when the pose passes a mark, and the player's are passed on here
//! with what the foot came down on.

use avian3d::prelude::*;
use bevy::prelude::*;

use super::Locomotion;
use crate::{
    character::animation::{Contact, Footfall},
    character::{ik::Footing, procedural::UpperBody},
    player::{CharacterState, Lean, Player, Posture, Stance, body::PlayerBody},
    world::terrain::{
        Heightmap, Surface,
        ground::{GroundCell, GroundMap},
        surface,
    },
};

/// The feet are on the terrain, not on something standing on it, when
/// they are this close to it, metres.
const ON_TERRAIN: f32 = 0.2;

/// In water deeper than this a foot comes down in water, metres.
const WET_FEET: f32 = 0.05;

/// How the player is moving, this frame.
#[derive(Component, Clone, Debug, Default)]
pub struct LocomotionState {
    /// Speed over the ground, m/s.
    pub speed: f32,
    /// The stance: 0 standing, 1 the lowest crouch.
    pub stance: f32,
    pub posture: Posture,
    /// The feet (or the body, lying) are on something.
    pub grounded: bool,
    /// The slow walk is on.
    pub walking: bool,
    /// What the terrain is like under the feet. `None` in the air, and on
    /// anything that is not the terrain (a floor, a crate): nothing says
    /// what those are made of yet.
    pub ground: Option<GroundCell>,
    /// What kind of ground that is: the lookup tyres use too
    /// (`world::terrain::surface`).
    pub surface: Option<Surface>,
    /// The water over the feet, metres; zero out of it.
    pub wading: f32,
    /// The water is too deep to stand in: the body treads it.
    pub treading: bool,
    /// The last foot that came down.
    pub last_step: Option<Footstep>,
    /// The lean: -1 all the way to the left, 1 to the right, as the body
    /// is now (what room there is included).
    pub lean: f32,
    /// How far up the body looks, radians: where its upper body and a
    /// rifle in its hands point, which is the view's pitch inside what
    /// the posture allows.
    pub aim_pitch: f32,
    /// Whether the left and the right foot stand on something, as the
    /// foot placement last found them (`character::ik::feet`): false in
    /// the air, lying down, and for a foot that is lifted or over a
    /// drop.
    pub foot_contact: [bool; 2],
    /// How far up to the hands the weapon is: 0 with none or in its
    /// slot, 1 in the hands (`player::weapon::state`).
    pub weapon_up: f32,
    /// How far the weapon is from the ready to the eye, 0 to 1.
    pub weapon_aim: f32,
}

/// One of the player's feet came down, or in a crawl a hand or a knee
/// (`kind` tells them apart).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Footstep {
    /// What came down: a foot, or a hand or a knee of a crawl.
    pub kind: Contact,
    /// The left one; otherwise the right.
    pub left: bool,
    /// Where, in the world.
    pub at: Vec3,
    /// How fast the player was going, m/s.
    pub speed: f32,
    /// The stance it was taken at.
    pub stance: f32,
    /// What it came down on, as [`LocomotionState::ground`].
    pub ground: Option<GroundCell>,
    /// The kind of ground, as [`LocomotionState::surface`].
    pub surface: Option<Surface>,
}

/// The terrain under a point at foot height, if that is what is there.
fn ground_under(
    feet: Vec3,
    heightmap: Option<&Heightmap>,
    map: Option<&GroundMap>,
) -> Option<GroundCell> {
    let height = heightmap?.height_at(feet.x, feet.z);
    ((feet.y - height).abs() <= ON_TERRAIN).then(|| map.map(|map| map.cell_at(feet.x, feet.z)))?
}

/// What the body's upper half and its feet are doing.
type Posing<'a> = (&'a UpperBody, Option<&'a Footing>);

type Moving<'a> = (
    &'a Transform,
    &'a LinearVelocity,
    &'a CharacterState,
    &'a Stance,
    &'a Posture,
    &'a Locomotion,
    &'a Lean,
    &'a mut LocomotionState,
);

pub(in crate::player) fn publish(
    heightmap: Option<Res<Heightmap>>,
    map: Option<Res<GroundMap>>,
    mut player: Single<Moving, With<Player>>,
    body: Option<Single<Posing, With<PlayerBody>>>,
) {
    let (transform, velocity, character, stance, posture, locomotion, lean, state) = &mut *player;
    state.lean = lean.amount;
    if let Some(body) = body {
        let (upper, footing) = *body;
        state.aim_pitch = upper.pitch;
        state.foot_contact = footing.map_or([false; 2], |footing| {
            [0, 1].map(|foot| footing.weight > 0.5 && footing.feet[foot].in_contact())
        });
    }
    state.speed = velocity.0.with_y(0.0).length();
    state.stance = stance.height;
    state.posture = **posture;
    state.grounded = character.grounded;
    state.walking = locomotion.walk;
    state.wading = locomotion.wading;
    state.treading = locomotion.treading;
    state.ground = character
        .grounded
        .then(|| ground_under(transform.translation, heightmap.as_deref(), map.as_deref()))
        .flatten();
    // The road's answer where one runs, the ground map's cell elsewhere.
    let feet = transform.translation;
    state.surface = if locomotion.wading > WET_FEET {
        // Water over the feet is what they come down in, whatever its bed.
        Some(Surface::Water)
    } else {
        state.ground.map(|cell| match map.as_deref() {
            Some(map) => map.surface_at(feet.x, feet.z),
            None => surface::of_cell(cell),
        })
    };
}

/// Passes on the footfalls of the player's body, with where they fell.
pub(in crate::player) fn footsteps(
    mut footfalls: MessageReader<Footfall>,
    mut steps: MessageWriter<Footstep>,
    body: Single<Entity, With<PlayerBody>>,
    mut player: Single<(&Transform, &mut LocomotionState), With<Player>>,
) {
    let (transform, state) = &mut *player;
    for footfall in footfalls.read() {
        if footfall.character != *body {
            continue;
        }
        let step = Footstep {
            kind: footfall.kind,
            left: footfall.left,
            at: transform.translation,
            speed: state.speed,
            stance: state.stance,
            ground: state.ground,
            surface: state.surface,
        };
        state.last_step = Some(step);
        steps.write(step);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_terrain_has_a_known_ground() {
        let heightmap = Heightmap::generate(16, 1.0, Default::default());
        let x = heightmap.origin().x + 5.0;
        let z = heightmap.origin().y + 5.0;
        let on = Vec3::new(x, heightmap.height_at(x, z) + 0.01, z);
        // Without a ground map nothing is known, on the terrain or off it.
        assert_eq!(ground_under(on, Some(&heightmap), None), None);
        assert_eq!(ground_under(on, None, None), None);
        assert_eq!(
            ground_under(on + Vec3::Y * 0.5, Some(&heightmap), None),
            None
        );
    }
}
