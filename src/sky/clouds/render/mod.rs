/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The cloud passes of each view, between the main pass (the sky is
//! already drawn) and the height fog:
//!
//! 1. [`march`]: ray march at trace resolution, writing in-scattered light,
//!    transmittance and the cloud distance.
//! 2. [`resolve`]: temporal accumulation at trace resolution. Last frame's
//!    result is reprojected through the cloud distance (moved by the cloud
//!    drift), clipped to the new frame's neighbourhood and blended in.
//! 3. [`composite`]: depth-aware upsample to full resolution, blending the
//!    clouds over the scene, `scene × transmittance + light`.
//!
//! The main world fills [`CloudFrame`] (the medium, the drift, the budget)
//! and the [`CloudView`] of the main camera (its matrices now and last
//! frame, its sizes). Both are extracted; the passes bind them with the
//! noise volumes, the weather map, the blue noise and the atmosphere's sky
//! cubemap.

mod composite;
mod debug_view;
mod march;
mod resolve;
mod shadow;
mod storm;

pub use debug_view::CloudDebugView;
pub(in crate::sky) use shadow::{CloudShadowGpu, CloudShadowLights};

use bevy::{
    camera::{Camera3dDepthTextureUsage, CameraUpdateSystems},
    diagnostic::FrameCount,
    pbr::{MeshPipelineSystems, MeshPipelineViewLayoutKey, MeshPipelineViewLayouts},
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        extract_component::{
            ComponentUniforms, ExtractComponent, ExtractComponentPlugin, UniformComponentPlugin,
        },
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{
                sampler, texture_2d, texture_3d, texture_cube, texture_depth_2d, uniform_buffer,
            },
            *,
        },
        renderer::{RenderDevice, RenderQueue},
        sync_world::RenderEntity,
        texture::{CachedTexture, GpuImage, TextureCache},
        view::{ExtractedView, ViewDepthStencilTexture},
    },
    transform::TransformSystems,
};

use super::{
    noise::{
        CloudNoise,
        blue::{BLUE_NOISE_SIZE, blue_noise_image},
    },
    settings,
    weather::{
        CloudDrift, CloudDriftSystems, DETAIL_TILE_METRES, SHAPE_TILE_METRES, WeatherMap,
        map::MAP_TILE_METRES,
    },
};
use crate::{
    core::CloudQuality,
    render::MainCamera,
    sky::{
        ambient::{SkyConstants, SkyMaps},
        atmosphere::EARTH_RADIUS,
        atmosphere::GROUND_ALBEDO,
        exposure::NIGHT_FLOOR_LUX,
    },
    weather::{
        WeatherState,
        precipitation::{Rain, RainModel, shower_share, showers},
        storm::{
            StormCells, StormLocal,
            lightning::light::{FlashLighting, MAX_GLOWS},
        },
    },
};
use storm::{FlashGlow, MAX_STORM_CLOUDS, StormCloud};

/// Format of the traced light and transmittance.
const COLOR_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
/// Format of the traced distances (cloud, end of march), metres.
const DEPTH_FORMAT: TextureFormat = TextureFormat::Rg32Float;

/// The cloud medium and budget for this frame, as the shaders read it
/// (`shaders/clouds/types.wesl`). Field order matters.
#[derive(Resource, Clone, Copy, Debug, Default, ShaderType, ExtractResource)]
#[extract_app(RenderApp)]
pub struct CloudFrame {
    /// Planet centre in world space and its radius (the atmosphere's).
    pub planet_center: Vec3,
    pub planet_radius: f32,
    /// Layer base and top above the ground, metres.
    pub base: f32,
    pub top: f32,
    /// Peak extinction, 1/m.
    pub extinction: f32,
    /// Sky cover, 0 to 1.
    pub cover: f32,
    /// Cloud type: 0 stratus, 0.5 stratocumulus, 1 cumulus.
    pub kind: f32,
    /// Hole filling of the deck, 0 to 1.
    pub fill: f32,
    /// Metres per repeat of the weather map and the shape noise.
    pub weather_tile: f32,
    pub shape_tile: f32,
    /// Drift of the weather map and the shape noise, metres.
    pub weather_offset: Vec2,
    pub shape_offset: Vec2,
    /// Drift of the detail noise (it also rises), metres.
    pub detail_offset: Vec3,
    pub detail_tile: f32,
    /// Weather drift last frame (the cloud mass's motion).
    pub previous_weather_offset: Vec2,
    pub steps: u32,
    pub light_steps: u32,
    /// Albedo of the ground under the clouds (light bounced up).
    pub ground_albedo: f32,
    /// Radiance of the airglow and starlight floor, cd/m².
    pub ambient_floor: f32,
    /// Frame counter for the blue-noise animation.
    pub frame: u32,
    /// Weight of the new frame in the temporal accumulation.
    pub history_blend: f32,
    /// [`CloudDebugView::code`]: 0 draws the lit clouds.
    pub debug_view: u32,
    /// The high cloud layer: the unit direction it moves in (XZ), how far
    /// it has moved along it (metres) and its cover, 0 to 1.
    pub high_axis: Vec2,
    pub high_travel: f32,
    pub high_cover: f32,
    /// Showers: how far the rain trails behind its cloud by the ground
    /// (metres, XZ), its extinction in the core of a distant shaft and in
    /// the shower around the eye, 1/m (0: none).
    pub rain_trail: Vec2,
    pub rain_extinction: f32,
    pub rain_local: f32,
    /// Storm cells: how far their rain trails by the ground (metres, XZ),
    /// the highest top (0 without cells), how many, and each one's cloud.
    pub storm_trail: Vec2,
    pub storm_top: f32,
    pub storm_count: u32,
    pub storms: [StormCloud; MAX_STORM_CLOUDS],
    /// Lightning: the flashes lit this frame and how many.
    pub flashes: [FlashGlow; MAX_GLOWS],
    pub flash_count: u32,
}

/// What the cloud passes need about the main camera, as the shaders read
/// it. Field order matters.
#[derive(Component, Clone, Copy, Debug, Default, ShaderType, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct CloudView {
    /// Unjittered view-projection now.
    pub clip_from_world: Mat4,
    /// From clip space to a point of the view ray, in the world's axes but
    /// from the eye: the inverse of the projection turned by the camera,
    /// without its place. The ray is that point's direction. (Through the
    /// inverse view-projection the ray is the small difference of two
    /// places a kilometre from the origin, and it moves by a pixel as the
    /// eye sways.)
    pub ray_from_clip: Mat4,
    /// Last frame's unjittered view-projection.
    pub previous_clip_from_world: Mat4,
    /// Render target and trace sizes, pixels.
    pub target_size: Vec2,
    pub trace_size: Vec2,
    /// 0 when last frame's matrices are not this camera's (first frame,
    /// resize).
    pub history_valid: u32,
}

/// The blue-noise tile.
#[derive(Resource, Clone, Debug, ExtractResource)]
#[extract_app(RenderApp)]
struct BlueNoise(Handle<Image>);

/// The weather map, extracted.
#[derive(Resource, Clone, Debug, ExtractResource)]
#[extract_app(RenderApp)]
struct ExtractedWeatherMap(Handle<Image>);

/// The atmosphere's sky cubemap for a view (unfiltered radiance).
#[derive(Component)]
struct CloudSkyMap(AssetId<Image>);

/// Per-view targets: this frame's trace, and the two resolved frames that
/// alternate as history (written this frame, read from last frame).
#[derive(Component)]
struct CloudTargets {
    color: CachedTexture,
    depth: CachedTexture,
    resolved_color: CachedTexture,
    resolved_depth: CachedTexture,
    history_color: CachedTexture,
    history_depth: CachedTexture,
}

/// Bind groups of a view's cloud passes. Only views whose inputs are all
/// ready get one; the passes skip the others (the composite included, so a
/// view never blends targets nothing has written).
#[derive(Component)]
struct CloudBindGroups {
    march: BindGroup,
    resolve: BindGroup,
    composite: BindGroup,
}

pub(in crate::sky::clouds) fn build(app: &mut App) {
    app.init_resource::<CloudFrame>()
        .init_resource::<CloudDebugView>()
        .add_plugins((
            ExtractResourcePlugin::<CloudFrame>::default(),
            ExtractResourcePlugin::<BlueNoise>::default(),
            ExtractResourcePlugin::<ExtractedWeatherMap>::default(),
            ExtractComponentPlugin::<CloudView>::default(),
            UniformComponentPlugin::<CloudView>::default(),
        ))
        .add_systems(Startup, make_blue_noise)
        .add_systems(
            Update,
            (follow_weather_map, update_frame)
                .chain()
                .after(CloudDriftSystems),
        )
        .add_systems(
            PostUpdate,
            update_views
                .after(CameraUpdateSystems)
                .after(TransformSystems::Propagate),
        )
        .add_observer(add_view);

    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<SpecializedRenderPipelines<CloudPipelines>>()
        .init_resource::<CloudFrameBuffer>()
        .add_systems(RenderStartup, init_pipelines.after(MeshPipelineSystems))
        .add_systems(ExtractSchedule, extract_sky_map)
        .add_systems(
            Render,
            (
                write_frame.in_set(RenderSystems::PrepareResources),
                prepare_targets.in_set(RenderSystems::PrepareResources),
                prepare_pipelines.in_set(RenderSystems::Prepare),
                prepare_bind_groups.in_set(RenderSystems::PrepareBindGroups),
            ),
        );
    march::build(render_app);
    resolve::build(render_app);
    shadow::build(render_app);
    composite::build(render_app);
}

fn make_blue_noise(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let _span = crate::core::profile::span("sky::clouds::render::make_blue_noise");
    commands.insert_resource(BlueNoise(
        images.add(blue_noise_image(BLUE_NOISE_SIZE, 0xb10e)),
    ));
}

fn follow_weather_map(mut commands: Commands, map: Option<Res<WeatherMap>>) {
    if let Some(map) = map.filter(|map| map.is_changed()) {
        commands.insert_resource(ExtractedWeatherMap(map.0.clone()));
    }
}

/// Gives the main camera a [`CloudView`] and makes its depth readable.
fn add_view(add: On<Add<MainCamera>>, mut commands: Commands, mut cameras: Query<&mut Camera3d>) {
    commands.entity(add.entity).insert(CloudView::default());
    if let Ok(mut camera) = cameras.get_mut(add.entity) {
        let usages = TextureUsages::from_bits_retain(camera.depth_texture_usages.0)
            | TextureUsages::TEXTURE_BINDING;
        if usages.bits() != camera.depth_texture_usages.0 {
            camera.depth_texture_usages = Camera3dDepthTextureUsage::from(usages);
        }
    }
}

/// Weight of the new frame in the clouds' history while a flash lights
/// them, and the flash's strength (its light at the player relative to
/// what the exposure is set for) over which it gets there.
const FLASH_HISTORY: f32 = 0.8;
const FLASH_BLEND: (f32, f32) = (0.01, 0.3);

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct RainShafts {
    trail: Vec2,
    extinction: f32,
    local: f32,
}

/// The showers of a state of the weather: the one around the eye (the
/// shower's part of the `rain` at the player) and the shafts under
/// distant cloud. Steady rain is the fog's (`sky::fog`).
fn rain_shafts(w: &WeatherState, rain: &Rain, storm_rain: f32) -> RainShafts {
    let convective = shower_share(w);
    let core = RainModel::for_rate(showers::core_rate(w));
    // A storm cell's rain at the eye is the fog's (`sky::fog::weather`).
    let liquid = 1.0 - w.snow_fraction.clamp(0.0, 1.0);
    let showers_rate = (rain.rate - storm_rain.max(0.0) * liquid).max(0.0);
    let local = RainModel::for_rate(showers::shower_rate(w, showers_rate)).extinction;
    if core.extinction <= 0.0 || convective <= 0.0 {
        return RainShafts { local, ..default() };
    }
    RainShafts {
        trail: showers::trail(w),
        extinction: core.extinction * convective,
        local,
    }
}

fn update_frame(
    weather: Res<WeatherState>,
    rain: Res<Rain>,
    (storms, storm, lightning): (Res<StormCells>, Res<StormLocal>, Res<FlashLighting>),
    drift: Res<CloudDrift>,
    quality: Res<CloudQuality>,
    debug_view: Res<CloudDebugView>,
    mut frame: ResMut<CloudFrame>,
) {
    let w = &*weather;
    let budget = settings::budget(quality.0);
    let shafts = rain_shafts(w, &rain, storm.rain);
    let (storms, storm_count, storm_top) = storm::storm_clouds(&storms.cells, w);
    let (flashes, flash_count) = storm::flash_glows(&lightning);
    // A flash is over in a frame or two: while one lights the clouds the
    // history counts for little, or the flash would show at a tenth of
    // its light and linger for ten frames.
    let flash = smoothstep(FLASH_BLEND.0, FLASH_BLEND.1, lightning.strength);
    let history_blend = budget.history_blend + (FLASH_HISTORY - budget.history_blend) * flash;
    *frame = CloudFrame {
        planet_center: Vec3::new(0.0, -EARTH_RADIUS, 0.0),
        planet_radius: EARTH_RADIUS,
        base: w.cloud_base,
        top: w.cloud_top.max(w.cloud_base + 1.0),
        extinction: w.cloud_extinction,
        cover: w.cloud_cover.clamp(0.0, 1.0),
        kind: w.cloud_type.clamp(0.0, 1.0),
        fill: w.cloud_fill.clamp(0.0, 1.0),
        weather_tile: MAP_TILE_METRES,
        shape_tile: SHAPE_TILE_METRES,
        weather_offset: drift.weather,
        shape_offset: drift.shape,
        detail_offset: drift.detail,
        detail_tile: DETAIL_TILE_METRES,
        previous_weather_offset: drift.previous_weather,
        steps: budget.steps,
        light_steps: budget.light_steps,
        ground_albedo: GROUND_ALBEDO.x,
        ambient_floor: NIGHT_FLOOR_LUX / std::f32::consts::PI,
        frame: frame.frame.wrapping_add(1),
        history_blend,
        debug_view: debug_view.code(),
        high_axis: drift.high_axis,
        high_travel: drift.high_travel,
        high_cover: w.high_cloud.clamp(0.0, 1.0),
        rain_trail: shafts.trail,
        rain_extinction: shafts.extinction,
        rain_local: shafts.local,
        storm_trail: storm::storm_trail(w),
        storm_top,
        storm_count,
        storms,
        flashes,
        flash_count,
    };
}

/// [`CloudView::ray_from_clip`] of a projection and the camera's turn.
fn ray_from_clip(clip_from_view: Mat4, rotation: Quat) -> Mat4 {
    Mat4::from_quat(rotation) * clip_from_view.inverse()
}

/// Unjittered matrices and sizes of each cloud view, keeping last frame's.
fn update_views(
    quality: Res<CloudQuality>,
    mut views: Query<(&Camera, &GlobalTransform, &mut CloudView)>,
) {
    let budget = settings::budget(quality.0);
    for (camera, transform, mut view) in &mut views {
        let Some(size) = camera.physical_target_size() else {
            continue;
        };
        let clip_from_world = camera.clip_from_view() * transform.to_matrix().inverse();
        let trace = budget.trace_size(size);
        // History is valid once the view has a frame behind it at this size.
        let valid = view.target_size == size.as_vec2() && view.trace_size == trace.as_vec2();
        let previous = if valid {
            view.clip_from_world
        } else {
            clip_from_world
        };
        *view = CloudView {
            clip_from_world,
            ray_from_clip: ray_from_clip(camera.clip_from_view(), transform.rotation()),
            previous_clip_from_world: previous,
            target_size: size.as_vec2(),
            trace_size: trace.as_vec2(),
            history_valid: u32::from(valid),
        };
    }
}

fn extract_sky_map(
    mut commands: Commands,
    cameras: Extract<Query<(RenderEntity, &SkyMaps), With<CloudView>>>,
) {
    // The clear sky: above and between the clouds the sky is clear.
    for (entity, maps) in &cameras {
        commands.entity(entity).insert(CloudSkyMap(maps.clear.id()));
    }
}

/// [`CloudFrame`] in a uniform buffer.
#[derive(Resource, Default)]
struct CloudFrameBuffer(UniformBuffer<CloudFrame>);

fn write_frame(
    frame: Res<CloudFrame>,
    mut buffer: ResMut<CloudFrameBuffer>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
) {
    buffer.0.set(*frame);
    buffer.0.write_buffer(&render_device, &render_queue);
}

fn prepare_targets(
    mut commands: Commands,
    mut texture_cache: ResMut<TextureCache>,
    render_device: Res<RenderDevice>,
    frame_count: Res<FrameCount>,
    views: Query<(Entity, &CloudView)>,
) {
    for (entity, view) in &views {
        let size = view.trace_size.as_uvec2().max(UVec2::ONE);
        let mut get = |label: &'static str, format: TextureFormat| {
            texture_cache.get(
                &render_device,
                TextureDescriptor {
                    label: Some(label),
                    size: Extent3d {
                        width: size.x,
                        height: size.y,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format,
                    usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
            )
        };
        let color = get("cloud_trace_color", COLOR_FORMAT);
        let depth = get("cloud_trace_depth", DEPTH_FORMAT);
        // The cache hands back the same texture for the same label each
        // frame; swapping the labels by frame parity makes them ping-pong.
        let color_a = get("cloud_history_color_a", COLOR_FORMAT);
        let color_b = get("cloud_history_color_b", COLOR_FORMAT);
        let depth_a = get("cloud_history_depth_a", DEPTH_FORMAT);
        let depth_b = get("cloud_history_depth_b", DEPTH_FORMAT);
        let targets = if frame_count.0.is_multiple_of(2) {
            CloudTargets {
                color,
                depth,
                resolved_color: color_a,
                resolved_depth: depth_a,
                history_color: color_b,
                history_depth: depth_b,
            }
        } else {
            CloudTargets {
                color,
                depth,
                resolved_color: color_b,
                resolved_depth: depth_b,
                history_color: color_a,
                history_depth: depth_a,
            }
        };
        commands.entity(entity).insert(targets);
    }
}

type BindGroupView = (
    Entity,
    &'static CloudTargets,
    &'static ViewDepthStencilTexture,
    &'static CloudSkyMap,
    &'static SkyConstants,
);

#[expect(clippy::too_many_arguments, reason = "a render system's inputs")]
fn prepare_bind_groups(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    pipeline_cache: Res<PipelineCache>,
    pipelines: Option<Res<CloudPipelines>>,
    frame: Res<CloudFrameBuffer>,
    view_uniforms: Res<ComponentUniforms<CloudView>>,
    noise: Option<Res<CloudNoise>>,
    (blue_noise, weather_map): (Option<Res<BlueNoise>>, Option<Res<ExtractedWeatherMap>>),
    images: Res<RenderAssets<GpuImage>>,
    views: Query<BindGroupView>,
) {
    let (Some(pipelines), Some(noise), Some(blue_noise), Some(weather_map)) =
        (pipelines, noise, blue_noise, weather_map)
    else {
        return;
    };
    let (Some(frame_binding), Some(view_binding), Some(blue), Some(weather)) = (
        frame.0.binding(),
        view_uniforms.uniforms().binding(),
        images.get(&blue_noise.0),
        images.get(&weather_map.0),
    ) else {
        return;
    };
    if !noise.ready {
        return;
    }
    for (entity, targets, depth, sky_map, constants) in &views {
        let (Some(depth_view), Some(sky)) = (
            depth.attachment.depth_stencil_views().depth_only_view(),
            images.get(sky_map.0),
        ) else {
            continue;
        };
        let march = render_device.create_bind_group(
            Some("cloud_march_bind_group"),
            &pipeline_cache.get_bind_group_layout(&pipelines.march_layout),
            &BindGroupEntries::sequential((
                frame_binding.clone(),
                &noise.shape.view,
                &noise.detail.view,
                &pipelines.noise_sampler,
                &weather.texture_view,
                view_binding.clone(),
                depth_view,
                &blue.texture_view,
                &constants.0.default_view,
            )),
        );
        let resolve = render_device.create_bind_group(
            Some("cloud_resolve_bind_group"),
            &pipeline_cache.get_bind_group_layout(&pipelines.resolve_layout),
            &BindGroupEntries::sequential((
                frame_binding.clone(),
                view_binding.clone(),
                &targets.color.default_view,
                &targets.depth.default_view,
                &targets.history_color.default_view,
                &targets.history_depth.default_view,
                &pipelines.linear_sampler,
            )),
        );
        let composite = render_device.create_bind_group(
            Some("cloud_composite_bind_group"),
            &pipeline_cache.get_bind_group_layout(&pipelines.composite_layout),
            &BindGroupEntries::sequential((
                frame_binding.clone(),
                view_binding.clone(),
                &targets.resolved_color.default_view,
                &targets.resolved_depth.default_view,
                &pipelines.linear_sampler,
                depth_view,
                &sky.texture_view,
                &weather.texture_view,
                &pipelines.noise_sampler,
                &constants.0.default_view,
            )),
        );
        commands.entity(entity).insert(CloudBindGroups {
            march,
            resolve,
            composite,
        });
    }
}

/// The passes, specialised per view layout.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum CloudPass {
    March,
    Resolve,
    Composite,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct CloudPipelineKey {
    pass: CloudPass,
    view_key: MeshPipelineViewLayoutKey,
    target_format: TextureFormat,
}

/// Layouts and shaders of the cloud passes.
#[derive(Resource)]
struct CloudPipelines {
    mesh_view_layouts: MeshPipelineViewLayouts,
    march_layout: BindGroupLayoutDescriptor,
    resolve_layout: BindGroupLayoutDescriptor,
    composite_layout: BindGroupLayoutDescriptor,
    noise_sampler: Sampler,
    linear_sampler: Sampler,
    march_shader: Handle<Shader>,
    resolve_shader: Handle<Shader>,
    composite_shader: Handle<Shader>,
    fullscreen: bevy::core_pipeline::FullscreenShader,
}

fn init_pipelines(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    mesh_view_layouts: Res<MeshPipelineViewLayouts>,
    fullscreen: Res<bevy::core_pipeline::FullscreenShader>,
    asset_server: Res<AssetServer>,
) {
    let float = TextureSampleType::Float { filterable: true };
    let unfilterable = TextureSampleType::Float { filterable: false };
    let march_layout = BindGroupLayoutDescriptor::new(
        "cloud_march_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<CloudFrame>(false),
                texture_3d(float),
                texture_3d(float),
                sampler(SamplerBindingType::Filtering),
                texture_2d(float),
                uniform_buffer::<CloudView>(true),
                texture_depth_2d(),
                texture_2d(unfilterable),
                // The sky constants row (`sky::ambient`).
                texture_2d(unfilterable),
            ),
        ),
    );
    let resolve_layout = BindGroupLayoutDescriptor::new(
        "cloud_resolve_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<CloudFrame>(false),
                uniform_buffer::<CloudView>(true),
                texture_2d(float),
                texture_2d(unfilterable),
                texture_2d(float),
                texture_2d(unfilterable),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    let composite_layout = BindGroupLayoutDescriptor::new(
        "cloud_composite_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<CloudFrame>(false),
                uniform_buffer::<CloudView>(true),
                texture_2d(float),
                texture_2d(unfilterable),
                sampler(SamplerBindingType::Filtering),
                texture_depth_2d(),
                texture_cube(float),
                // The high cloud layer: the weather map as its noise, a
                // repeating sampler and the sky constants row.
                texture_2d(float),
                sampler(SamplerBindingType::Filtering),
                texture_2d(unfilterable),
            ),
        ),
    );
    let linear = |address: AddressMode| SamplerDescriptor {
        address_mode_u: address,
        address_mode_v: address,
        address_mode_w: address,
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        mipmap_filter: MipmapFilterMode::Linear,
        ..default()
    };
    commands.insert_resource(CloudPipelines {
        mesh_view_layouts: mesh_view_layouts.clone(),
        march_layout,
        resolve_layout,
        composite_layout,
        noise_sampler: render_device.create_sampler(&linear(AddressMode::Repeat)),
        linear_sampler: render_device.create_sampler(&linear(AddressMode::ClampToEdge)),
        march_shader: asset_server.load(march::SHADER),
        resolve_shader: asset_server.load(resolve::SHADER),
        composite_shader: asset_server.load(composite::SHADER),
        fullscreen: fullscreen.clone(),
    });
}

impl SpecializedRenderPipeline for CloudPipelines {
    type Key = CloudPipelineKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        let mut shader_defs = Vec::new();
        if key.view_key.contains(MeshPipelineViewLayoutKey::ATMOSPHERE) {
            shader_defs.push("ATMOSPHERE".into());
        }
        let view_layout = self.mesh_view_layouts.get_view_layout(key.view_key);
        let (label, layout, shader, targets) = match key.pass {
            CloudPass::March => (
                "cloud_march_pipeline",
                self.march_layout.clone(),
                self.march_shader.clone(),
                vec![
                    Some(ColorTargetState::from(COLOR_FORMAT)),
                    Some(ColorTargetState::from(DEPTH_FORMAT)),
                ],
            ),
            CloudPass::Resolve => (
                "cloud_resolve_pipeline",
                self.resolve_layout.clone(),
                self.resolve_shader.clone(),
                vec![
                    Some(ColorTargetState::from(COLOR_FORMAT)),
                    Some(ColorTargetState::from(DEPTH_FORMAT)),
                ],
            ),
            CloudPass::Composite => (
                "cloud_composite_pipeline",
                self.composite_layout.clone(),
                self.composite_shader.clone(),
                vec![Some(ColorTargetState {
                    format: key.target_format,
                    // scene × transmittance + light.
                    blend: Some(BlendState {
                        color: BlendComponent {
                            src_factor: BlendFactor::One,
                            dst_factor: BlendFactor::SrcAlpha,
                            operation: BlendOperation::Add,
                        },
                        alpha: BlendComponent {
                            src_factor: BlendFactor::Zero,
                            dst_factor: BlendFactor::One,
                            operation: BlendOperation::Add,
                        },
                    }),
                    write_mask: ColorWrites::ALL,
                })],
            ),
        };
        RenderPipelineDescriptor {
            label: Some(label.into()),
            layout: vec![view_layout.main_layout, layout],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader,
                shader_defs,
                targets,
                ..default()
            }),
            ..default()
        }
    }
}

/// Pipeline ids of a view.
#[derive(Component)]
struct CloudPipelineIds {
    march: CachedRenderPipelineId,
    resolve: CachedRenderPipelineId,
    composite: CachedRenderPipelineId,
}

fn prepare_pipelines(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<CloudPipelines>>,
    pipeline: Option<Res<CloudPipelines>>,
    views: Query<(Entity, &ExtractedView), With<CloudView>>,
    view_key_cache: Res<bevy::pbr::ViewKeyCache>,
) {
    let Some(pipeline) = pipeline else {
        return;
    };
    for (entity, view) in &views {
        let Some(mesh_key) = view_key_cache.get(&view.retained_view_entity) else {
            continue;
        };
        let view_key: MeshPipelineViewLayoutKey = (*mesh_key).into();
        // The cloud passes read single-sampled depth; the game runs MSAA off.
        if view_key.contains(MeshPipelineViewLayoutKey::MULTISAMPLED) {
            continue;
        }
        let mut specialize = |pass| {
            pipelines.specialize(
                &pipeline_cache,
                &pipeline,
                CloudPipelineKey {
                    pass,
                    view_key,
                    target_format: view.target_format,
                },
            )
        };
        let ids = CloudPipelineIds {
            march: specialize(CloudPass::March),
            resolve: specialize(CloudPass::Resolve),
            composite: specialize(CloudPass::Composite),
        };
        commands.entity(entity).insert(ids);
    }
}

/// Records one fullscreen draw of a cloud pass into `attachments`, timed
/// under `label`.
fn fullscreen_pass(
    ctx: &mut bevy::render::renderer::RenderContext,
    label: &'static str,
    attachments: &[Option<RenderPassColorAttachment>],
    pipeline: &RenderPipeline,
    view_bind_group: &bevy::pbr::MeshViewBindGroup,
    bind_group: &BindGroup,
    view_index: u32,
) {
    use bevy::render::diagnostic::RecordDiagnostics;

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), label);
    {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some(label),
                color_attachments: attachments,
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &view_bind_group.main, &view_bind_group.main_offsets);
        pass.set_bind_group(1, bind_group, &[view_index]);
        pass.draw(0..3, 0..1);
    }
    time_span.end(ctx.command_encoder());
}

/// A target the pass overwrites entirely.
fn overwrite(view: &TextureView) -> Option<RenderPassColorAttachment<'_>> {
    Some(RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: Operations {
            load: LoadOp::Clear(default()),
            store: StoreOp::Store,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ray of a pixel the way the shaders make it.
    fn ray(ray_from_clip: Mat4, ndc: Vec2) -> Vec3 {
        let near = ray_from_clip * ndc.extend(1.0).extend(1.0);
        (near.truncate() / near.w).normalize()
    }

    /// The same ray through the inverse view-projection, as it was made
    /// before: a point of the near plane less the eye.
    fn ray_through_the_world(clip_from_view: Mat4, eye: Transform, ndc: Vec2) -> Vec3 {
        let world_from_clip = (clip_from_view * eye.to_matrix().inverse()).inverse();
        let near = world_from_clip * ndc.extend(1.0).extend(1.0);
        (near.truncate() / near.w - eye.translation).normalize()
    }

    #[test]
    fn a_swaying_eye_does_not_move_the_cloud_rays() {
        // Bevy's default perspective: 45 degrees, near plane at 0.1 m.
        let clip_from_view =
            Mat4::perspective_infinite_reverse_rh(std::f32::consts::FRAC_PI_4, 16.0 / 9.0, 0.1);
        let rotation = Quat::from_euler(EulerRot::YXZ, 0.7, 0.2, 0.0);
        let pixel = 2.0 / (clip_from_view.y_axis.y * 1080.0);
        let ndc = Vec2::new(0.4, 0.3);
        let steady = ray(ray_from_clip(clip_from_view, rotation), ndc);
        // The eye a breath's worth to and fro, far from the origin.
        let mut worst = 0.0_f32;
        for step in 0..200 {
            let sway = 0.004 * (step as f32 * 0.37).sin();
            let place = Vec3::new(1262.0 + sway, 9.0 + 0.5 * sway, -1643.0 - sway);
            let eye = Transform::from_translation(place).with_rotation(rotation);
            let old = ray_through_the_world(clip_from_view, eye, ndc);
            worst = worst.max(old.angle_between(steady));
        }
        // What was wrong: the old ray is out by a good part of a pixel.
        assert!(worst > 0.2 * pixel, "old error {} pixels", worst / pixel);
        // The ray is the camera's own direction through that pixel.
        let view = clip_from_view.inverse() * ndc.extend(1.0).extend(1.0);
        let truth = rotation * (view.truncate() / view.w).normalize();
        assert!(steady.angle_between(truth) < 0.01 * pixel);
    }
}
