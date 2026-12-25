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
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use serde::Deserialize;

use super::{data::Water, mesh, ripples};
use crate::{
    app::AppState,
    core::{GraphicsQuality, WaterQuality},
    world::{
        crossings,
        map::MapDef,
        terrain::{Heightmap, ground::SurfaceWater},
        wind::{Wind, WindGusts, WindSystems, WindUniform},
    },
};

const SHADER: &str = "shaders/water/surface.wesl";
const LOOK_RON: &str = include_str!("../../../assets/data/water.ron");

/// Grid of the river's sheet near the camera and far from it, metres.
const FINE_STEP: f32 = 1.0;
const COARSE_STEP: f32 = 8.0;
/// A cell shows its fine mesh while its middle is nearer than this,
/// metres: every vertex within 60 m of the camera is then a fine one.
const FINE_RANGE: f32 = 110.0;
/// The mesh's swell has died out this far from the camera, metres: within
/// the fine mesh.
const SWELL_RANGE: f32 = 60.0;
/// The wind's ripples travel downwind at the first speed in a calm and
/// this much faster for every m/s of wind, m/s.
const RIPPLE_TRAVEL: (f32, f32) = (0.25, 0.05);
/// The wind's smaller ripples lie in a tile this many times the edge of
/// the current's (`surface.wesl`, `WIND_FINE`).
const WIND_FINE: f32 = 1.7;
/// What a quality tier gives the water (handoff M3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterBudget {
    /// Steps of the reflection's march across the screen; none, and the
    /// water reflects the sky alone.
    pub reflection_steps: u32,
    /// The bed is seen where the ripples have shifted it.
    pub refraction: bool,
    /// Every layer of small waves; otherwise the one that rides the
    /// current stands in for the wind's and the riffles' too.
    pub layers: bool,
    /// The grid of the near mesh, metres.
    pub fine_step: f32,
}

impl WaterBudget {
    pub fn of(tier: GraphicsQuality) -> Self {
        let (reflection_steps, refraction, layers, fine_step) = match tier {
            GraphicsQuality::Low => (0, false, false, FINE_STEP),
            GraphicsQuality::Medium => (12, true, true, FINE_STEP),
            GraphicsQuality::High => (24, true, true, FINE_STEP),
            GraphicsQuality::Ultra => (48, true, true, 0.5 * FINE_STEP),
        };
        Self {
            reflection_steps,
            refraction,
            layers,
            fine_step,
        }
    }

    /// As the shader's `quality`.
    fn gpu(&self) -> Vec4 {
        let flag = |on: bool| f32::from(u8::from(on));
        Vec4::new(
            self.reflection_steps as f32,
            flag(self.refraction),
            flag(self.layers),
            0.0,
        )
    }
}

/// The grid the near mesh was laid with, metres.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
struct LaidStep(f32);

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
    pub visibility: f32,
    pub flow_period: f32,
    pub wind_slope: f32,
    pub riffle_slope: f32,
    pub swell: (f32, f32),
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
    /// (See [`WaterBudget::gpu`].) x: steps of the reflection's march across the screen, 0 for the sky
    /// alone. y: 1 where the bed is refracted.
    pub quality: Vec4,
    /// x: the current's clock, seconds. y: how long a copy of the small
    /// waves rides the current, seconds. z: how thickly rain falls on the
    /// water, 0 to 1. w: the steepness the wind adds at 10 m/s.
    pub motion: Vec4,
    /// How far the wind has carried its ripples, metres: xy the smaller
    /// tile's, zw the larger's, each wrapped to its tile.
    pub drift: Vec4,
    /// x: steepness of the standing riffles. y, z: height and length of
    /// the swell of broken water, metres. w: the distance by which the
    /// mesh's swell has died out, metres.
    pub riffles: Vec4,
    /// xyz: what the water looks like from inside it, as the screen shows
    /// it (`under::murk`). w: the murk's density, per metre.
    pub murk: Vec4,
    /// The window of moving water (`super::waves`): xy its corner in the
    /// world, z its edge, metres; w 1 while it is awake.
    pub waves: Vec4,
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
            quality: Vec4::ZERO,
            motion: Vec4::new(0.0, look.flow_period, 0.0, look.wind_slope),
            drift: Vec4::ZERO,
            riffles: Vec4::new(look.riffle_slope, look.swell.0, look.swell.1, SWELL_RANGE),
            murk: super::under::murk(look).extend(super::under::density(look.visibility)),
            waves: Vec4::ZERO,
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
    /// The wind and its gusts, as the grass has them (`world::wind`).
    #[uniform(3)]
    pub wind: WindUniform,
    #[texture(4)]
    #[sampler(5)]
    pub gusts: Handle<Image>,
    /// The moving water round the camera (`super::waves`).
    #[texture(6)]
    #[sampler(7)]
    pub waves: Handle<Image>,
}

impl Material for WaterMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    // Seen from below as well as from above.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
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
pub struct WaterMaterialHandle(pub Handle<WaterMaterial>);

/// What moves the surface, carried from frame to frame.
#[derive(Resource, Clone, Copy, Debug, Default)]
struct WaterClock {
    /// Seconds, wrapped to a whole number of flow periods.
    flow: f32,
    /// How far the wind has carried its two layers of ripples, metres.
    fine: Vec2,
    broad: Vec2,
}

impl WaterClock {
    /// The clock wraps after this many flow periods.
    const PERIODS: f32 = 64.0;

    fn advance(&mut self, dt: f32, wind: &Wind, look: &WaterLook) {
        self.flow = (self.flow + dt).rem_euclid(look.flow_period * Self::PERIODS);
        let travel = wind.mean_direction * ((RIPPLE_TRAVEL.0 + RIPPLE_TRAVEL.1 * wind.speed) * dt);
        // The smaller ripples run slower than the larger.
        // (A hair below zero wraps to the tile's whole edge: that is zero.)
        let wrap = |v: Vec2, tile: f32| {
            let one = |x: f32| {
                let x = x.rem_euclid(tile);
                if x < tile { x } else { 0.0 }
            };
            Vec2::new(one(v.x), one(v.y))
        };
        self.fine = wrap(self.fine + 0.7 * travel, look.ripple_tiles.0 * WIND_FINE);
        self.broad = wrap(self.broad + travel, look.ripple_tiles.1);
    }
}

/// The wind, the rain and the clocks into the material, every frame.
fn update_material(
    time: Res<Time>,
    wind: Res<Wind>,
    rain: Res<SurfaceWater>,
    look: Res<WaterLook>,
    handle: Res<WaterMaterialHandle>,
    mut clock: ResMut<WaterClock>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    clock.advance(time.delta_secs(), &wind, &look);
    if let Some(mut material) = materials.get_mut(&handle.0) {
        material.params.motion.x = clock.flow;
        material.params.motion.z = rain.rain.clamp(0.0, 1.0);
        material.params.drift = Vec4::new(clock.fine.x, clock.fine.y, clock.broad.x, clock.broad.y);
        material.wind = wind.gpu();
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_surface(
    mut commands: Commands,
    water: Res<Water>,
    map: Option<Res<MapDef>>,
    heightmap: Res<Heightmap>,
    (look, quality): (Res<WaterLook>, Res<WaterQuality>),
    wind: Res<Wind>,
    gusts: Res<WindGusts>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    if water.river().is_none() {
        return;
    }
    let _span = crate::core::profile::span("world::water::spawn_surface");
    let budget = WaterBudget::of(**quality);
    let mut params = WaterParams::new(&look);
    params.quality = budget.gpu();
    let wave_map = images.add(super::waves::image());
    let material = materials.add(WaterMaterial {
        params,
        ripples: images.add(ripples::image(RIPPLE_SEED)),
        wind: wind.gpu(),
        gusts: gusts.0.clone(),
        waves: wave_map.clone(),
    });
    commands.insert_resource(super::waves::WaveMap(wave_map));
    commands.insert_resource(WaterMaterialHandle(material.clone()));
    lay(
        &mut commands,
        &water,
        map.as_deref(),
        &heightmap,
        &mut meshes,
        &material,
        budget.fine_step,
    );
}

/// A change of tier: the shader's share at once, and the near mesh laid
/// again if its grid is another.
#[allow(clippy::too_many_arguments)]
fn follow_quality(
    mut commands: Commands,
    quality: Res<WaterQuality>,
    water: Res<Water>,
    map: Option<Res<MapDef>>,
    heightmap: Res<Heightmap>,
    (handle, laid): (Res<WaterMaterialHandle>, Res<LaidStep>),
    pieces: Query<Entity, With<WaterSurface>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<WaterMaterial>>,
) {
    let budget = WaterBudget::of(**quality);
    if let Some(mut material) = materials.get_mut(&handle.0) {
        material.params.quality = budget.gpu();
    }
    if laid.0 != budget.fine_step {
        for piece in &pieces {
            commands.entity(piece).despawn();
        }
        lay(
            &mut commands,
            &water,
            map.as_deref(),
            &heightmap,
            &mut meshes,
            &handle.0,
            budget.fine_step,
        );
    }
}

/// Lays the pieces of the surface, the near ones on a grid of
/// `fine_step` metres.
fn lay(
    commands: &mut Commands,
    water: &Water,
    map: Option<&MapDef>,
    heightmap: &Heightmap,
    meshes: &mut Assets<Mesh>,
    material: &Handle<WaterMaterial>,
    fine_step: f32,
) {
    let (Some(river), Some(brook)) = (water.river(), water.brook()) else {
        return;
    };
    commands.insert_resource(LaidStep(fine_step));
    // What breaks the water besides its own bed: the bridge's piers and
    // the brook running in.
    let breaks = mesh::Breaks {
        obstacles: map
            .map(crossings::bridge_piers)
            .unwrap_or_default()
            .into_iter()
            .map(|(at, reach, half_width)| mesh::Obstacle {
                at,
                reach,
                half_width,
            })
            .collect(),
        mouth: mesh::brook_mouth(brook, river.level),
    };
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
    for (cell, geometry) in mesh::river_cells(river, heightmap, &breaks, fine_step) {
        piece(
            format!("River {},{} near", cell.x, cell.y),
            geometry,
            Some((0.0, FINE_RANGE)),
        );
        count += 1;
    }
    for (cell, geometry) in mesh::river_cells(river, heightmap, &breaks, COARSE_STEP) {
        piece(
            format!("River {},{} far", cell.x, cell.y),
            geometry,
            Some((FINE_RANGE, f32::MAX)),
        );
        count += 1;
    }
    piece(
        "River beyond the map".to_owned(),
        mesh::river_beyond(water, river, heightmap, BEYOND),
        None,
    );
    for (cell, geometry) in mesh::brook_cells(brook, river.level, heightmap) {
        piece(format!("Brook {},{}", cell.x, cell.y), geometry, None);
        count += 1;
    }
    info!("{count} pieces of water surface laid, the near ones every {fine_step} m");
}

pub(super) fn build(app: &mut App) {
    app.add_plugins(MaterialPlugin::<WaterMaterial>::default())
        .init_resource::<WaterLook>()
        .init_resource::<WaterClock>()
        .add_systems(OnEnter(AppState::InGame), spawn_surface)
        .add_systems(
            Update,
            follow_quality.run_if(
                resource_exists::<LaidStep>
                    .and_then(resource_changed::<WaterQuality>)
                    .and_then(not(resource_added::<WaterQuality>)),
            ),
        )
        .add_systems(
            Update,
            update_material
                .after(WindSystems)
                .run_if(resource_exists::<WaterMaterialHandle>),
        );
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
        assert!(look.flow_period > 0.0);
    }

    /// Handoff M3's tiers: Low reflects the sky alone, does not refract
    /// and has one layer of detail; High has everything; Ultra a finer
    /// mesh and a longer march.
    #[test]
    fn the_tiers_give_what_the_handoff_says() {
        let low = WaterBudget::of(GraphicsQuality::Low);
        assert_eq!(
            (low.reflection_steps, low.refraction, low.layers),
            (0, false, false)
        );
        assert_eq!(low.gpu(), Vec4::ZERO);
        let high = WaterBudget::of(GraphicsQuality::High);
        assert!(high.reflection_steps > 0 && high.refraction && high.layers);
        assert_eq!(high.gpu(), Vec4::new(24.0, 1.0, 1.0, 0.0));
        let ultra = WaterBudget::of(GraphicsQuality::Ultra);
        assert!(ultra.fine_step < high.fine_step);
        assert!(ultra.reflection_steps > high.reflection_steps);
        assert_eq!(low.fine_step, high.fine_step);
    }

    /// The clocks stay within their wraps and the ripples go downwind.
    #[test]
    fn the_clock_wraps_and_the_ripples_travel_downwind() {
        let look = WaterLook::default();
        let mut wind = Wind::from_settings(&Default::default());
        wind.set_mean(270.0, 8.0, 0.0);
        let mut clock = WaterClock::default();
        clock.advance(1.0, &wind, &look);
        // A west wind blows towards +X.
        assert!(
            clock.broad.x > 0.5 && clock.broad.y.abs() < 1e-3,
            "{clock:?}"
        );
        assert!(clock.fine.x < clock.broad.x);
        for _ in 0..2000 {
            clock.advance(0.5, &wind, &look);
        }
        assert!(clock.flow < look.flow_period * WaterClock::PERIODS);
        assert!(clock.broad.max_element() < look.ripple_tiles.1);
        assert!(clock.fine.max_element() < look.ripple_tiles.0 * WIND_FINE);
    }
}
