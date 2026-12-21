/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Bolts: the channels of ground flashes, drawn.
//!
//! Each ground flash in [`Lightning`] gets a [`Channel`] grown once from
//! its seed. Every frame its pieces are given the light that fell into the
//! frame ([`Flash::candela_at`]), spread along the main channel: every
//! return stroke lights the main channel, only the first lights the
//! branches (later strokes run down the one path that reached the ground),
//! so a flash flickers over a few hundred milliseconds and its branches
//! show at the start. The air between dims it (`sky::fog`, which carries
//! the rain's extinction), and its top fades into the cloud base.

pub mod channel;
mod render;

use std::collections::HashMap;

use bevy::{prelude::*, render::extract_resource::ExtractResource};

pub use channel::Channel;

use super::{Flash, FlashKind, Lightning, light::Comfort};
use crate::{core::Settings, render::MainCamera, sky::FogState};

/// The channel fades into the cloud over this height below where it
/// leaves it, metres.
const CLOUD_FADE: f32 = 90.0;
/// Pieces with less light than this are not drawn, cd/m.
const FAINTEST: f32 = 0.5;
/// The frame a held flash (a capture) is shown for, seconds.
const HELD_FRAME: f32 = 1.0 / 60.0;

/// One piece of a channel as the shader reads it
/// (`shaders/weather/lightning/bolt.wesl`): where it starts and its light
/// per metre (cd/m), and where it ends and its light relative to the main
/// channel's.
pub type BoltPiece = [Vec4; 2];

/// The pieces of every channel lit this frame.
#[derive(Resource, Clone, Debug, Default, ExtractResource)]
#[extract_app(bevy::render::RenderApp)]
pub struct BoltFrame {
    pub pieces: Vec<BoltPiece>,
}

/// Marks the views the bolts are drawn in.
#[derive(
    Component, Clone, Copy, Debug, Default, bevy::render::extract_component::ExtractComponent,
)]
#[extract_app(bevy::render::RenderApp)]
pub struct BoltView;

pub(super) fn build(app: &mut App) {
    app.init_resource::<BoltFrame>()
        .add_observer(add_view)
        .add_systems(PostUpdate, update_frame.after(TransformSystems::Propagate));
    render::build(app);
}

fn add_view(add: On<Add<MainCamera>>, mut commands: Commands) {
    commands.entity(add.entity).insert(BoltView);
}

/// The pieces of a flash's channel with their light for a frame of
/// `seconds`, seen from `eye` through air of extinction `air` (1/m);
/// `scale` is the photosensitivity setting's factor on the light.
pub fn lit_pieces(
    flash: &Flash,
    channel: &Channel,
    (seconds, scale): (f32, f32),
    eye: Vec3,
    air: f32,
    pieces: &mut Vec<BoltPiece>,
) {
    let all = flash.candela_at(flash.age, seconds) * scale;
    if all <= 0.0 {
        return;
    }
    let first = flash.first_candela_at(flash.age, seconds) * scale;
    let middle = 0.5 * (flash.source + flash.ground);
    let through = (-air.max(0.0) * middle.distance(eye)).exp();
    let per_metre = through / channel.length.max(1.0);
    for piece in &channel.pieces {
        let candela = if piece.branch { first } else { all };
        let height = 0.5 * (piece.from.y + piece.to.y);
        let below = ((flash.source.y - height) / CLOUD_FADE).clamp(0.0, 1.0);
        let relative = piece.light * below * below * (3.0 - 2.0 * below);
        let light = candela * per_metre * relative;
        if light > FAINTEST {
            pieces.push([piece.from.extend(light), piece.to.extend(relative)]);
        }
    }
}

fn update_frame(
    time: Res<Time>,
    lightning: Res<Lightning>,
    settings: Res<Settings>,
    fog: Option<Res<FogState>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut channels: Local<HashMap<u32, Channel>>,
    mut frame: ResMut<BoltFrame>,
) {
    let any = lightning
        .flashes
        .iter()
        .any(|flash| flash.kind == FlashKind::Ground);
    if !any {
        if !frame.pieces.is_empty() {
            frame.pieces.clear();
        }
        channels.clear();
        return;
    }
    let eye = camera
        .single()
        .map_or(Vec3::ZERO, GlobalTransform::translation);
    let air = fog.map_or(0.0, |fog| fog.extinction_at(eye.y));
    let seconds = if lightning.held.is_some() {
        HELD_FRAME
    } else {
        time.delta_secs().max(1e-3)
    };
    // The photosensitivity setting: dimmer, and without the flicker.
    let comfort = Comfort::of(settings.graphics.lightning_flashes);
    let shown = (seconds.max(comfort.window), comfort.scale);
    channels.retain(|seed, _| lightning.flashes.iter().any(|flash| flash.seed == *seed));
    frame.pieces.clear();
    for flash in &lightning.flashes {
        if flash.kind != FlashKind::Ground {
            continue;
        }
        let channel = channels
            .entry(flash.seed)
            .or_insert_with(|| Channel::grow(flash.source, flash.ground, flash.seed));
        lit_pieces(flash, channel, shown, eye, air, &mut frame.pieces);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flash() -> (Flash, Channel) {
        let flash = Flash::ground(Vec3::new(200.0, 900.0, 0.0), Vec3::ZERO, 3000.0, 1.0, 9);
        let channel = Channel::grow(flash.source, flash.ground, flash.seed);
        (flash, channel)
    }

    fn light(pieces: &[BoltPiece], channel: &Channel, branch: bool) -> f32 {
        // Pieces come out in the channel's order, less the faint ones.
        pieces
            .iter()
            .filter(|piece| {
                channel.pieces.iter().any(|p| {
                    p.branch == branch && p.from == piece[0].xyz() && p.to == piece[1].xyz()
                })
            })
            .map(|piece| piece[0].w * piece[0].xyz().distance(piece[1].xyz()))
            .sum()
    }

    #[test]
    fn the_first_stroke_lights_the_branches_the_others_only_the_channel() {
        let (mut flash, channel) = flash();
        assert!(flash.strokes.len() >= 2, "pick a seed with several strokes");
        let dt = 1.0 / 60.0;
        let eye = Vec3::new(0.0, 2.0, 1500.0);
        // The frame of the first stroke.
        flash.age = dt;
        let mut first = Vec::new();
        lit_pieces(&flash, &channel, (dt, 1.0), eye, 0.0, &mut first);
        assert!(light(&first, &channel, true) > 0.0);
        // The frame of the second: the branches have only their afterglow.
        flash.age = flash.strokes[1].at + dt;
        let mut second = Vec::new();
        lit_pieces(&flash, &channel, (dt, 1.0), eye, 0.0, &mut second);
        let ratio =
            |pieces: &[BoltPiece]| light(pieces, &channel, true) / light(pieces, &channel, false);
        assert!(ratio(&second) < 0.3 * ratio(&first));
        // Between strokes the channel is far dimmer than in one.
        flash.age = flash.strokes[1].at - 0.004;
        let mut between = Vec::new();
        lit_pieces(&flash, &channel, (0.004, 1.0), eye, 0.0, &mut between);
        assert!(light(&between, &channel, false) < 0.2 * light(&first, &channel, false));
    }

    #[test]
    fn the_channel_carries_the_flashs_light() {
        let (mut flash, channel) = flash();
        let dt = 1.0 / 60.0;
        flash.age = dt;
        let mut pieces = Vec::new();
        lit_pieces(&flash, &channel, (dt, 1.0), Vec3::ZERO, 0.0, &mut pieces);
        // The main channel's pieces add up to the flash's intensity, less
        // what the cloud hides at the top.
        let main = light(&pieces, &channel, false);
        let all = flash.candela_at(dt, dt);
        assert!(main < all && main > 0.85 * all, "{main} of {all}");
        // Rain between dims it.
        let mut dimmed = Vec::new();
        lit_pieces(
            &flash,
            &channel,
            (dt, 1.0),
            Vec3::new(0.0, 0.0, 2000.0),
            1e-3,
            &mut dimmed,
        );
        assert!(light(&dimmed, &channel, false) < 0.2 * main);
    }
}
