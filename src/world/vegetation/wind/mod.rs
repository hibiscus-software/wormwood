/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The wind in the plants. The motion itself is in the vertex shaders
//! (`assets/shaders/vegetation/wind.wesl`): leaves flutter, limbs swing
//! about their pivots, trunks lean and sway, each from the wind field of
//! `world::wind` at the plant's foot. This module hands the shaders that
//! field: one small buffer, rewritten every frame and bound by every plant
//! material, and the gust texture.
//!
//! The same buffer carries the water on the surfaces, for the wet look,
//! and where the fade between levels of detail starts its pattern this
//! frame (`fade.wesl`).

use bevy::{asset::RenderAssetUsages, prelude::*, render::storage::ShaderBuffer};

use crate::{
    core::Settings,
    world::{
        terrain::ground::SurfaceWater,
        wind::{Wind, WindGusts, WindSystems},
    },
};

/// What every plant material binds beside its own textures.
#[derive(Resource, Clone, Debug)]
pub struct PlantFrame {
    /// `PlantFrame` in `wind.wesl`: the wind, then the water.
    pub buffer: Handle<ShaderBuffer>,
    pub gusts: Handle<Image>,
}

/// The buffer's floats: the wind as `WindField` lays it out, the water on
/// the surfaces (soak, film, rain, standing water), then the fade's shift.
fn frame_data(wind: &Wind, water: &SurfaceWater, fade: UVec2) -> Vec<f32> {
    let mut data = Vec::with_capacity(20);
    data.extend_from_slice(&wind.gpu().to_array());
    data.extend_from_slice(&[water.soak, water.film, water.rain, water.puddles]);
    data.extend_from_slice(&[fade.x as f32, fade.y as f32, 0.0, 0.0]);
    data
}

/// Where the 4 x 4 fade pattern starts on frame `frame`: each of its 16
/// places once every 16 frames, neighbours in time far apart in the
/// pattern.
fn fade_shift(frame: u32) -> UVec2 {
    let place = frame.wrapping_mul(7) % 16;
    UVec2::new(place % 4, place / 4)
}

fn create(
    mut commands: Commands,
    wind: Res<Wind>,
    gusts: Res<WindGusts>,
    water: Res<SurfaceWater>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let _span = crate::core::profile::span("world::vegetation::wind::create");
    let buffer = buffers.add(ShaderBuffer::new(
        frame_data(&wind, &water, UVec2::ZERO),
        RenderAssetUsages::RENDER_WORLD,
    ));
    commands.insert_resource(PlantFrame {
        buffer,
        gusts: gusts.0.clone(),
    });
}

fn update(
    wind: Res<Wind>,
    water: Res<SurfaceWater>,
    frame: Res<PlantFrame>,
    settings: Res<Settings>,
    mut count: Local<u32>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    *count = count.wrapping_add(1);
    // Only temporal anti-aliasing adds the moving pattern up; without it
    // the pattern would crawl.
    let fade = if settings.graphics.taa {
        fade_shift(*count)
    } else {
        UVec2::ZERO
    };
    if let Some(mut buffer) = buffers.get_mut(&frame.buffer) {
        *buffer = ShaderBuffer::new(
            frame_data(&wind, &water, fade),
            RenderAssetUsages::RENDER_WORLD,
        );
    }
}

pub(super) fn build(app: &mut App) {
    app.add_systems(PostStartup, create).add_systems(
        Update,
        update
            .after(WindSystems)
            .run_if(resource_exists::<PlantFrame>),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::WindSettings;

    #[test]
    fn frame_is_the_wind_then_the_water() {
        let wind = Wind::from_settings(&WindSettings::default());
        let water = SurfaceWater {
            soak: 0.1,
            film: 0.2,
            puddles: 0.4,
            rain: 0.3,
        };
        let data = frame_data(&wind, &water, UVec2::new(3, 1));
        assert_eq!(data.len(), 20);
        assert_eq!(data[2], wind.speed);
        assert_eq!(&data[12..16], &[0.1, 0.2, 0.3, 0.4]);
        assert_eq!(&data[16..18], &[3.0, 1.0]);
    }

    #[test]
    fn the_fade_visits_every_place_in_sixteen_frames() {
        let mut seen = [false; 16];
        for frame in 100..116 {
            let shift = fade_shift(frame);
            assert!(shift.x < 4 && shift.y < 4);
            seen[(shift.y * 4 + shift.x) as usize] = true;
        }
        assert!(seen.iter().all(|&s| s));
    }
}
