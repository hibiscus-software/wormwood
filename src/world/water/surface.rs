/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The water's surface in the world: its meshes ([`super::mesh`]) and the
//! one material both the river and the brook are drawn with
//! (`assets/shaders/water/surface.wesl`).
//!
//! The material is drawn in Bevy's transmissive pass, after the opaque
//! scene and with a copy of it to look through (the camera needs
//! `ScreenSpaceTransmission`, which `render::camera` gives it). It writes
//! depth there, so rain and anything else drawn blended afterwards is
//! hidden where it lies under the surface. It is not in the prepass: the
//! prepass's depth is what the shader reads as the bed.

use bevy::{
    camera::visibility::VisibilityRange,
    light::NotShadowCaster,
    pbr::{Material, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use serde::Deserialize;

use super::{data::Water, mesh, ripples};
use crate::{app::AppState, world::terrain::Heightmap};

const SHADER: &str = "shaders/water/surface.wesl";
const LOOK_RON: &str = include_str!("../../../assets/data/water.ron");

/// Grid of the river's sheet near the camera and far from it, metres.
const FINE_STEP: f32 = 1.0;
const COARSE_STEP: f32 = 8.0;
/// A cell shows its fine mesh while its middle is nearer than this,
/// metres: every vertex within 60 m of the camera is then a fine one.
const FINE_RANGE: f32 = 110.0;
/// Steps of the reflection's march across the screen.
const REFLECTION_STEPS: f32 = 24.0;
/// Seed of the small waves.
const RIPPLE_SEED: u32 = 0x7155;
/// The sheet runs this far over the apron beyond the map's edge, metres.
const BEYOND: f32 = 1000.0;

/// The look of the water, from `assets/data/water.ron`.
#[derive(Resource, Deserialize, Clone, Copy, Debug)]
pub struct WaterLook {
    pub absorption: (f32, f32, f32),
    pub scatter: (f32, f32, f32),
    pub edge_fade: f32,
    pub refraction: f32,
    pub roughness: f32,
    pub ripple_tiles: (f32, f32),
    pub ripple_slope: f32,
}

impl Default for WaterLook {
    fn default() -> Self {
        ron::from_str(LOOK_RON).expect("assets/data/water.ron parses")
    }
}

/// Uniform block shared with `surface.wesl`. Field order matters.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct WaterParams {
    /// xyz: absorption per metre of depth looking straight down. w: the
    /// refraction's reach.
    pub absorption: Vec4,
    /// xyz: the water's own colour. w: the depth over which the surface
    /// fades in at the edge, metres.
    pub scatter: Vec4,
    /// x: roughness of the still surface.
    pub surface: Vec4,
    /// xy: the edges of the two tiles the small waves are laid in, metres.
    /// z: their steepness in a calm (root mean square of the slope).
    pub ripples: Vec4,
    /// x: steps of the reflection's march across the screen, 0 for the sky
    /// alone. y: 1 where the bed is refracted.
    pub quality: Vec4,
}

impl WaterParams {
    fn new(look: &WaterLook) -> Self {
        let (ar, ag, ab) = look.absorption;
        let (sr, sg, sb) = look.scatter;
        Self {
            absorption: Vec4::new(ar, ag, ab, look.refraction),
            scatter: Vec4::new(sr, sg, sb, look.edge_fade),
            surface: Vec4::new(look.roughness, 0.0, 0.0, 0.0),
            ripples: Vec4::new(
                look.ripple_tiles.0,
                look.ripple_tiles.1,
                look.ripple_slope,
                0.0,
            ),
            quality: Vec4::new(REFLECTION_STEPS, 1.0, 0.0, 0.0),
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct WaterMaterial {
    #[uniform(0)]
    pub params: WaterParams,
    /// The slopes of the small waves (`super::ripples`).
    #[texture(1)]
    #[sampler(2)]
    pub ripples: Handle<Image>,
}

impl Material for WaterMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    // After the opaque scene, with a copy of it bound.
    fn reads_view_transmission_texture(&self) -> bool {
        true
    }

    // The prepass's depth is the bed's; the surface throws no shadow.
    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// A piece of the water's surface.
#[derive(Component, Debug)]
pub struct WaterSurface;

/// The one water material.
#[derive(Resource, Clone, Debug)]
#[expect(
    dead_code,
    reason = "the wind and the rain write to it from the next commits on"
)]
pub struct WaterMaterialHandle(pub Handle<WaterMaterial>);

fn spawn_surface(
    mut commands: Commands,
    water: Res<Water>,
    heightmap: Res<Heightmap>,
    look: Res<WaterLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    let (Some(river), Some(brook)) = (water.river(), water.brook()) else {
        return;
    };
    let _span = crate::core::profile::span("world::water::spawn_surface");
    let material = materials.add(WaterMaterial {
        params: WaterParams::new(&look),
        ripples: images.add(ripples::image(RIPPLE_SEED)),
    });
    commands.insert_resource(WaterMaterialHandle(material.clone()));
    let mut piece = |name: String, geometry: mesh::SurfaceGeometry, range: Option<(f32, f32)>| {
        let mut entity = commands.spawn((
            WaterSurface,
            Name::new(name),
            Mesh3d(meshes.add(geometry.into_mesh())),
            MeshMaterial3d(material.clone()),
            NotShadowCaster,
            Transform::default(),
        ));
        if let Some((start, end)) = range {
            entity.insert(VisibilityRange {
                start_margin: start..start,
                end_margin: end..end,
                use_aabb: true,
            });
        }
    };
    let mut count = 0;
    for (cell, geometry) in mesh::river_cells(river, &heightmap, FINE_STEP) {
        piece(
            format!("River {},{} near", cell.x, cell.y),
            geometry,
            Some((0.0, FINE_RANGE)),
        );
        count += 1;
    }
    for (cell, geometry) in mesh::river_cells(river, &heightmap, COARSE_STEP) {
        piece(
            format!("River {},{} far", cell.x, cell.y),
            geometry,
            Some((FINE_RANGE, f32::MAX)),
        );
        count += 1;
    }
    piece(
        "River beyond the map".to_owned(),
        mesh::river_beyond(&water, river, &heightmap, BEYOND),
        None,
    );
    for (cell, geometry) in mesh::brook_cells(brook, river.level, &heightmap) {
        piece(format!("Brook {},{}", cell.x, cell.y), geometry, None);
        count += 1;
    }
    info!("{count} pieces of water surface laid");
}

pub(super) fn build(app: &mut App) {
    app.add_plugins(MaterialPlugin::<WaterMaterial>::default())
        .init_resource::<WaterLook>()
        .add_systems(OnEnter(AppState::InGame), spawn_surface);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_parses_and_takes_blue_first() {
        let look = WaterLook::default();
        let (r, g, b) = look.absorption;
        assert!(r < g && g < b);
        // Clear over 10 cm, the bed gone by 1.2 m.
        assert!((-g * 0.1).exp() > 0.7 && (-g * 1.2).exp() < 0.05);
        assert!(look.edge_fade > 0.0 && look.roughness > 0.0);
        assert!(look.ripple_tiles.0 < look.ripple_tiles.1 && look.ripple_slope < 0.1);
        let params = WaterParams::new(&look);
        assert_eq!(params.absorption.w, look.refraction);
    }
}
