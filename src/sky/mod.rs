/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Sky: atmosphere, sun, moon, stars and exposure, all driven by the
//! world clock. Clouds follow in stage 04.

mod atmosphere;
mod celestial;
mod exposure;
mod moon;
mod stars;
mod sun;

pub use celestial::SkyState;

use bevy::prelude::*;

pub struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        // Space behind the atmosphere is black; ambient light comes from the
        // atmosphere's environment map. The only global ambient is the night
        // floor the atmosphere does not model (airglow and starlight): a
        // uniform sky of radiance L gives a horizontal illuminance of pi L.
        app.insert_resource(ClearColor(Color::BLACK))
            .insert_resource(GlobalAmbientLight {
                brightness: exposure::NIGHT_FLOOR_LUX / std::f32::consts::PI,
                ..GlobalAmbientLight::NONE
            });
        atmosphere::build(app);
        celestial::build(app);
        sun::build(app);
        moon::build(app);
        stars::build(app);
        exposure::build(app);
    }
}
