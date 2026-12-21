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
//! The same buffer carries the water on the surfaces, for the wet look.

use bevy::{asset::RenderAssetUsages, prelude::*, render::storage::ShaderBuffer};

use crate::world::{
    terrain::ground::SurfaceWater,
    wind::{Wind, WindGusts, WindSystems},
};

/// What every plant material binds beside its own textures.
#[derive(Resource, Clone, Debug)]
pub struct PlantFrame {
    /// `PlantFrame` in `wind.wesl`: the wind, then the water.
    pub buffer: Handle<ShaderBuffer>,
    pub gusts: Handle<Image>,
}

/// The buffer's floats: the wind as `WindField` lays it out, then the
/// water on the surfaces (soak, film, rain, standing water).
fn frame_data(wind: &Wind, water: &SurfaceWater) -> Vec<f32> {
    let mut data = Vec::with_capacity(16);
    data.extend_from_slice(&wind.gpu().to_array());
    data.extend_from_slice(&[water.soak, water.film, water.rain, water.puddles]);
    data
}

fn create(
    mut commands: Commands,
    wind: Res<Wind>,
    gusts: Res<WindGusts>,
    water: Res<SurfaceWater>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let buffer = buffers.add(ShaderBuffer::new(
        frame_data(&wind, &water),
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
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    if let Some(mut buffer) = buffers.get_mut(&frame.buffer) {
        *buffer = ShaderBuffer::new(frame_data(&wind, &water), RenderAssetUsages::RENDER_WORLD);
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
        let data = frame_data(&wind, &water);
        assert_eq!(data.len(), 16);
        assert_eq!(data[2], wind.speed);
        assert_eq!(&data[12..], &[0.1, 0.2, 0.3, 0.4]);
    }
}
