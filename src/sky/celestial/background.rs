/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The celestial background: one material drawn at infinity (depth 0) behind
//! everything, so the atmosphere pass attenuates it like real sky. It renders
//! the sun disc, the moon and the stars in physical units.

use bevy::{
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};

use super::SkyState;
use crate::core::Settings;

const SHADER: &str = "shaders/sky/celestial.wesl";

/// Bounds for the `sun_disc_scale` setting.
const SUN_DISC_SCALE_RANGE: (f32, f32) = (1.0, 8.0);

/// Uniform block shared with `celestial.wesl`. Field order matters.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct SkyParams {
    /// Unit vector towards the sun.
    pub sun_direction: Vec3,
    /// Drawn angular radius of the sun, radians.
    pub sun_angular_radius: f32,
    /// Unit vector towards the moon.
    pub moon_direction: Vec3,
    pub moon_angular_radius: f32,
    /// Lunar north, perpendicular to `moon_direction`.
    pub moon_north: Vec3,
    /// Scale from albedo × sunlight to radiance, see `moon` module.
    pub moon_radiance_scale: f32,
    /// Rotation from world to equatorial coordinates.
    pub equatorial_from_world: Mat3,
    /// Solar illuminance above the atmosphere, lux.
    pub sun_illuminance: f32,
    /// Earthshine illuminance on the moon's night side relative to sunlight.
    pub earthshine: f32,
    pub star_brightness: f32,
    /// Bit 0: moon albedo texture present. Bit 1: star map present.
    pub flags: u32,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct SkyMaterial {
    #[uniform(0)]
    pub params: SkyParams,
    #[texture(1)]
    #[sampler(2)]
    pub moon_albedo: Option<Handle<Image>>,
    #[texture(3)]
    #[sampler(4)]
    pub stars: Option<Handle<Image>>,
}

impl Material for SkyMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        "shaders/sky/celestial_prepass.wesl".into()
    }

    fn enable_shadows() -> bool {
        false
    }

    /// The camera sits inside the sphere, so it sees the back faces.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = Some(Face::Front);
        Ok(())
    }
}

/// Handle to the one sky material, updated every frame from [`SkyState`].
#[derive(Resource, Debug)]
pub struct SkyMaterialHandle(pub Handle<SkyMaterial>);

pub(super) fn build(app: &mut App) {
    app.add_plugins(MaterialPlugin::<SkyMaterial>::default())
        .add_systems(Startup, spawn_background);
}

fn spawn_background(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let material = materials.add(SkyMaterial {
        params: SkyParams::default(),
        moon_albedo: None,
        stars: None,
    });
    commands.insert_resource(SkyMaterialHandle(material.clone()));
    // Vertices are used as directions only, so the mesh's size and position
    // are irrelevant and any closed mesh around the origin works.
    commands.spawn((
        Name::new("Celestial background"),
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().ico(2).expect("valid icosphere"))),
        MeshMaterial3d(material),
        Transform::default(),
        NoFrustumCulling,
        NotShadowCaster,
    ));
}

/// Copies the parts of [`SkyState`] the shader needs. Moon and star fields
/// are filled by their own modules.
pub(super) fn update_params(
    state: Res<SkyState>,
    settings: Res<Settings>,
    handle: Res<SkyMaterialHandle>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    let Some(mut material) = materials.get_mut(&handle.0) else {
        return;
    };
    let params = &mut material.params;
    params.sun_direction = state.sun_direction;
    let (min_scale, max_scale) = SUN_DISC_SCALE_RANGE;
    let disc_scale = settings.sky.sun_disc_scale.clamp(min_scale, max_scale);
    // The shader spreads the illuminance over the drawn disc, so a larger
    // disc gets a lower radiance and the same total light.
    params.sun_angular_radius = state.sun_angular_radius * disc_scale;
    params.sun_illuminance = state.sun_illuminance;
    params.equatorial_from_world = state.world_from_equatorial.transpose();
}
