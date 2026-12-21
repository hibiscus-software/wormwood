/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The height-fog passes, after the main pass and the clouds (the sky,
//! aerial perspective and clouds are already in the image):
//!
//! 1. `fog_direct` (half resolution): the sun's and moon's light scattered
//!    by the fog, with the shadow cascades (shafts) and the cloud shadow
//!    maps, jittered along the ray (`shaders/sky/fog_direct.wesl`).
//! 2. `fog_resolve` (half resolution): temporal accumulation of (1),
//!    reprojected through each pixel's ray end (`fog_resolve.wesl`).
//! 3. `height_fog` (full resolution): the exact transmittance, the ambient
//!    in-scatter over a few segments, and (2) upsampled against depth,
//!    blended as `inscatter + scene × transmittance`, the composition Bevy's
//!    volumetric fog uses (`fog.wesl`).
//!
//! (1) and (2) are skipped when no shadow-casting light is bright enough
//! against the sky to show shafts ([`HeightFog::direct_weight`] is 0).
//!
//! The passes bind the mesh view bind group (lights, shadow cascades, the
//! atmosphere's transmittance LUT, the view) like `bevy_pbr`'s volumetric
//! fog, plus their own group: the fog uniform, the depth buffer, the sky
//! light constants (`sky::ambient`) and the cloud shadow maps.

use bevy::{
    camera::{Camera3dDepthTextureUsage, CameraUpdateSystems},
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d},
    diagnostic::FrameCount,
    pbr::{
        MeshPipelineSystems, MeshPipelineViewLayoutKey, MeshPipelineViewLayouts, MeshViewBindGroup,
        ViewKeyCache, resources::AtmosphereTextures,
    },
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_resource::{
            binding_types::{
                sampler, texture_2d, texture_3d, texture_depth_2d, texture_depth_2d_multisampled,
                uniform_buffer,
            },
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::{CachedTexture, TextureCache},
        view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget},
    },
    transform::TransformSystems,
};

use crate::sky::{
    ambient::{AmbientPass, SkyConstants},
    clouds::{CloudShadowGpu, CloudShadowLights},
};

const SHADER: &str = "shaders/sky/fog.wesl";
const DIRECT_SHADER: &str = "shaders/sky/fog_direct.wesl";
const RESOLVE_SHADER: &str = "shaders/sky/fog_resolve.wesl";
/// Format of the half-resolution direct light (rgb) and ray length (a).
const DIRECT_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// The fog pass in the `Core3d` schedule, for passes that must draw before
/// it (the clouds: mist and haze lie in front of them).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FogPass;

/// The fog medium and quality on a camera, as the shaders read it. Inserted
/// and kept up to date by `sky::fog` from [`super::FogState`]; removing it
/// turns the passes off. Field order matters (`fog_medium.wesl`).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, ShaderType, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct HeightFog {
    /// Mist layer: x = extinction at the base (1/m), y = scale height (m).
    pub mist: Vec4,
    /// Haze layer, same layout.
    pub haze: Vec4,
    pub base_height: f32,
    pub albedo: f32,
    pub anisotropy: f32,
    /// Albedo of the ground under the fog (light bounced up into it).
    pub ground_albedo: f32,
    /// Radiance of the airglow and starlight floor, cd/m².
    pub ambient_floor: f32,
    /// Distance covered by shadow cascades; shafts are traced inside it.
    pub shadow_distance: f32,
    /// Direct-light segments inside and beyond the shadow distance.
    pub near_steps: u32,
    pub far_steps: u32,
    /// Ambient segments over the whole ray.
    pub ambient_steps: u32,
    /// Share of the direct light drawn, 0 to 1: it fades out as the beam
    /// becomes too weak against the sky to show shafts, and at 0 the
    /// half-resolution passes are skipped.
    pub direct_weight: f32,
    /// The atmosphere's aerial-view table: its reach (m) and depth slices
    /// (0: no atmosphere, no correction). Its clear-sky haze over the
    /// terrain is corrected for the cover in the composite.
    pub aerial_max_distance: f32,
    pub aerial_slices: f32,
}

/// The main camera's unjittered matrices now and last frame, for the
/// temporal resolve. Field order matters (`fog_medium.wesl`).
#[derive(Component, Clone, Copy, Debug, Default, ShaderType, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct FogView {
    pub world_from_clip: Mat4,
    pub previous_clip_from_world: Mat4,
    pub target_size: Vec2,
    /// 0 when last frame left no usable history (first frame, resize, the
    /// direct light was off).
    pub history_valid: u32,
}

/// Per-view half-resolution targets: this frame's direct light and the two
/// resolved frames that alternate as history.
#[derive(Component)]
struct FogTargets {
    direct: CachedTexture,
    resolved: CachedTexture,
    history: CachedTexture,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum FogStage {
    Direct,
    Resolve,
    Composite,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FogPipelineKey {
    stage: FogStage,
    view_key: MeshPipelineViewLayoutKey,
    target_format: TextureFormat,
}

#[derive(Component)]
struct FogPipelineIds {
    direct: CachedRenderPipelineId,
    resolve: CachedRenderPipelineId,
    composite: CachedRenderPipelineId,
}

#[derive(Resource)]
struct FogPipeline {
    mesh_view_layouts: MeshPipelineViewLayouts,
    /// Indexed by "multisampled depth".
    direct_layouts: [BindGroupLayoutDescriptor; 2],
    resolve_layout: BindGroupLayoutDescriptor,
    composite_layouts: [BindGroupLayoutDescriptor; 2],
    linear_sampler: Sampler,
    shaders: [Handle<Shader>; 3],
    fullscreen: FullscreenShader,
}

pub(super) fn build(app: &mut App) {
    app.add_plugins((
        ExtractComponentPlugin::<HeightFog>::default(),
        UniformComponentPlugin::<HeightFog>::default(),
        ExtractComponentPlugin::<FogView>::default(),
        UniformComponentPlugin::<FogView>::default(),
    ))
    .add_observer(add_view)
    .add_systems(
        PostUpdate,
        update_views
            .after(CameraUpdateSystems)
            .after(TransformSystems::Propagate),
    );

    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<SpecializedRenderPipelines<FogPipeline>>()
        .add_systems(RenderStartup, init_pipeline.after(MeshPipelineSystems))
        .add_systems(
            Render,
            (
                prepare_targets.in_set(RenderSystems::PrepareResources),
                prepare_pipelines.in_set(RenderSystems::Prepare),
            ),
        )
        .add_systems(
            Core3d,
            height_fog
                .in_set(FogPass)
                .after(AmbientPass)
                .after(Core3dSystems::MainPass)
                .before(Core3dSystems::EarlyPostProcess),
        );
}

/// The passes read the depth buffer and keep a view history.
fn add_view(add: On<Add<HeightFog>>, mut commands: Commands, mut cameras: Query<&mut Camera3d>) {
    commands.entity(add.entity).insert(FogView::default());
    if let Ok(mut camera) = cameras.get_mut(add.entity) {
        let usages = TextureUsages::from_bits_retain(camera.depth_texture_usages.0)
            | TextureUsages::TEXTURE_BINDING;
        if usages.bits() != camera.depth_texture_usages.0 {
            camera.depth_texture_usages = Camera3dDepthTextureUsage::from(usages);
        }
    }
}

/// Unjittered matrices of each fog view, keeping last frame's.
fn update_views(mut views: Query<(&Camera, &GlobalTransform, &HeightFog, &mut FogView)>) {
    for (camera, transform, fog, mut view) in &mut views {
        let Some(size) = camera.physical_target_size() else {
            continue;
        };
        let clip_from_world = camera.clip_from_view() * transform.to_matrix().inverse();
        let size = size.as_vec2();
        // Last frame left a history if it had this size and drew the
        // direct light (`target_size` is zero after a frame without it).
        let valid = view.target_size == size;
        let previous = if valid {
            view.world_from_clip.inverse()
        } else {
            clip_from_world
        };
        *view = FogView {
            world_from_clip: clip_from_world.inverse(),
            previous_clip_from_world: previous,
            target_size: if fog.direct_weight > 0.0 {
                size
            } else {
                Vec2::ZERO
            },
            history_valid: u32::from(valid),
        };
    }
}

fn prepare_targets(
    mut commands: Commands,
    mut texture_cache: ResMut<TextureCache>,
    render_device: Res<RenderDevice>,
    frame_count: Res<FrameCount>,
    views: Query<(Entity, &ViewTarget), With<HeightFog>>,
) {
    for (entity, target) in &views {
        let size = target.main_texture().size();
        let half = Extent3d {
            width: size.width.div_ceil(2).max(1),
            height: size.height.div_ceil(2).max(1),
            depth_or_array_layers: 1,
        };
        let mut get = |label: &'static str| {
            texture_cache.get(
                &render_device,
                TextureDescriptor {
                    label: Some(label),
                    size: half,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: DIRECT_FORMAT,
                    usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
            )
        };
        let direct = get("fog_direct");
        // Same label, same texture each frame: swapping the labels by frame
        // parity makes the two alternate (as Bevy's TAA does).
        let (a, b) = (get("fog_direct_history_a"), get("fog_direct_history_b"));
        let (resolved, history) = if frame_count.0.is_multiple_of(2) {
            (a, b)
        } else {
            (b, a)
        };
        commands.entity(entity).insert(FogTargets {
            direct,
            resolved,
            history,
        });
    }
}

fn init_pipeline(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    mesh_view_layouts: Res<MeshPipelineViewLayouts>,
    fullscreen: Res<FullscreenShader>,
    asset_server: Res<AssetServer>,
) {
    let filterable = TextureSampleType::Float { filterable: true };
    let unfilterable = TextureSampleType::Float { filterable: false };
    let depth = |multisampled: bool| {
        if multisampled {
            texture_depth_2d_multisampled()
        } else {
            texture_depth_2d()
        }
    };
    let direct_layout = |multisampled: bool| {
        BindGroupLayoutDescriptor::new(
            "fog_direct_layout",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    uniform_buffer::<HeightFog>(true),
                    depth(multisampled),
                    texture_2d(unfilterable),
                    uniform_buffer::<CloudShadowLights>(false),
                    texture_2d(filterable),
                    texture_2d(filterable),
                    sampler(SamplerBindingType::Filtering),
                ),
            ),
        )
    };
    let composite_layout = |multisampled: bool| {
        BindGroupLayoutDescriptor::new(
            "height_fog_layout",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    uniform_buffer::<HeightFog>(true),
                    depth(multisampled),
                    texture_2d(unfilterable),
                    texture_2d(unfilterable),
                    texture_3d(filterable),
                    sampler(SamplerBindingType::Filtering),
                ),
            ),
        )
    };
    let resolve_layout = BindGroupLayoutDescriptor::new(
        "fog_resolve_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<HeightFog>(true),
                uniform_buffer::<FogView>(true),
                texture_2d(unfilterable),
                texture_2d(filterable),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    commands.insert_resource(FogPipeline {
        mesh_view_layouts: mesh_view_layouts.clone(),
        direct_layouts: [direct_layout(false), direct_layout(true)],
        resolve_layout,
        composite_layouts: [composite_layout(false), composite_layout(true)],
        linear_sampler: render_device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        }),
        shaders: [
            asset_server.load(DIRECT_SHADER),
            asset_server.load(RESOLVE_SHADER),
            asset_server.load(SHADER),
        ],
        fullscreen: fullscreen.clone(),
    });
}

impl SpecializedRenderPipeline for FogPipeline {
    type Key = FogPipelineKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        // Hardware 2x2 PCF for the shadow lookups, as volumetric fog does.
        let mut shader_defs = vec!["SHADOW_FILTER_METHOD_HARDWARE_2X2".into()];
        let multisampled = key
            .view_key
            .contains(MeshPipelineViewLayoutKey::MULTISAMPLED);
        if multisampled {
            shader_defs.push("MULTISAMPLED".into());
        }
        if key.view_key.contains(MeshPipelineViewLayoutKey::ATMOSPHERE) {
            shader_defs.push("ATMOSPHERE".into());
        }
        let view_layout = self.mesh_view_layouts.get_view_layout(key.view_key);
        let ms = usize::from(multisampled);
        let (label, layout, shader, target) = match key.stage {
            FogStage::Direct => (
                "fog_direct_pipeline",
                self.direct_layouts[ms].clone(),
                self.shaders[0].clone(),
                ColorTargetState::from(DIRECT_FORMAT),
            ),
            FogStage::Resolve => (
                "fog_resolve_pipeline",
                self.resolve_layout.clone(),
                self.shaders[1].clone(),
                ColorTargetState::from(DIRECT_FORMAT),
            ),
            FogStage::Composite => (
                "height_fog_pipeline",
                self.composite_layouts[ms].clone(),
                self.shaders[2].clone(),
                ColorTargetState {
                    format: key.target_format,
                    // scene × transmittance + inscatter (transmittance is grey).
                    blend: Some(BlendState {
                        color: BlendComponent {
                            src_factor: BlendFactor::One,
                            dst_factor: BlendFactor::OneMinusSrcAlpha,
                            operation: BlendOperation::Add,
                        },
                        alpha: BlendComponent {
                            src_factor: BlendFactor::Zero,
                            dst_factor: BlendFactor::One,
                            operation: BlendOperation::Add,
                        },
                    }),
                    write_mask: ColorWrites::ALL,
                },
            ),
        };
        RenderPipelineDescriptor {
            label: Some(label.into()),
            layout: vec![view_layout.main_layout, layout],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader,
                shader_defs,
                targets: vec![Some(target)],
                ..default()
            }),
            ..default()
        }
    }
}

fn prepare_pipelines(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<FogPipeline>>,
    pipeline: Option<Res<FogPipeline>>,
    views: Query<(Entity, &ExtractedView), With<HeightFog>>,
    view_key_cache: Res<ViewKeyCache>,
) {
    let Some(pipeline) = pipeline else {
        return;
    };
    for (entity, view) in &views {
        let Some(mesh_key) = view_key_cache.get(&view.retained_view_entity) else {
            continue;
        };
        let mut specialize = |stage| {
            pipelines.specialize(
                &pipeline_cache,
                &pipeline,
                FogPipelineKey {
                    stage,
                    view_key: (*mesh_key).into(),
                    target_format: view.target_format,
                },
            )
        };
        let ids = FogPipelineIds {
            direct: specialize(FogStage::Direct),
            resolve: specialize(FogStage::Resolve),
            composite: specialize(FogStage::Composite),
        };
        commands.entity(entity).insert(ids);
    }
}

/// What the fog passes read from each view.
type FogViewQuery = (
    &'static ViewTarget,
    &'static ViewDepthStencilTexture,
    &'static FogPipelineIds,
    &'static FogTargets,
    &'static HeightFog,
    &'static DynamicUniformIndex<HeightFog>,
    &'static DynamicUniformIndex<FogView>,
    &'static MeshViewBindGroup,
    &'static Msaa,
    &'static SkyConstants,
    &'static AtmosphereTextures,
);

/// One fullscreen draw into `target` (cleared first, or blended over),
/// timed under `label`.
#[expect(clippy::too_many_arguments, reason = "one draw's inputs")]
fn draw(
    ctx: &mut RenderContext,
    label: &'static str,
    target: &TextureView,
    clear: bool,
    pipeline: &RenderPipeline,
    view_bind_group: &MeshViewBindGroup,
    bind_group: &BindGroup,
    offsets: &[u32],
) {
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), label);
    {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: if clear {
                            LoadOp::Clear(default())
                        } else {
                            LoadOp::Load
                        },
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &view_bind_group.main, &view_bind_group.main_offsets);
        pass.set_bind_group(1, bind_group, offsets);
        pass.draw(0..3, 0..1);
    }
    time_span.end(ctx.command_encoder());
}

fn height_fog(
    view: ViewQuery<FogViewQuery>,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Option<Res<FogPipeline>>,
    fog_uniforms: Res<ComponentUniforms<HeightFog>>,
    view_uniforms: Res<ComponentUniforms<FogView>>,
    cloud_shadows: Option<Res<CloudShadowGpu>>,
    mut ctx: RenderContext,
) {
    // The cloud shadow maps exist from the first rendered frame on.
    let (Some(pipeline), Some(cloud_shadows)) = (pipeline, cloud_shadows) else {
        return;
    };
    let (
        target,
        depth,
        ids,
        targets,
        fog,
        fog_index,
        view_index,
        view_bind_group,
        msaa,
        constants,
        atmosphere,
    ) = view.into_inner();
    let (
        Some(direct_pipeline),
        Some(resolve_pipeline),
        Some(composite_pipeline),
        Some(fog_binding),
        Some(view_binding),
        Some(depth_view),
        Some(shadow_lights),
    ) = (
        pipeline_cache.get_render_pipeline(ids.direct),
        pipeline_cache.get_render_pipeline(ids.resolve),
        pipeline_cache.get_render_pipeline(ids.composite),
        fog_uniforms.uniforms().binding(),
        view_uniforms.uniforms().binding(),
        depth.attachment.depth_stencil_views().depth_only_view(),
        cloud_shadows.lights.binding(),
    )
    else {
        return;
    };
    let ms = usize::from(!matches!(*msaa, Msaa::Off));
    let device = ctx.render_device().clone();

    if fog.direct_weight > 0.0 {
        let direct = device.create_bind_group(
            Some("fog_direct_bind_group"),
            &pipeline_cache.get_bind_group_layout(&pipeline.direct_layouts[ms]),
            &BindGroupEntries::sequential((
                fog_binding.clone(),
                depth_view,
                &constants.0.default_view,
                shadow_lights,
                &cloud_shadows.views[0],
                &cloud_shadows.views[1],
                &cloud_shadows.sampler,
            )),
        );
        draw(
            &mut ctx,
            "fog_direct",
            &targets.direct.default_view,
            true,
            direct_pipeline,
            view_bind_group,
            &direct,
            &[fog_index.index()],
        );
        let resolve = device.create_bind_group(
            Some("fog_resolve_bind_group"),
            &pipeline_cache.get_bind_group_layout(&pipeline.resolve_layout),
            &BindGroupEntries::sequential((
                fog_binding.clone(),
                view_binding,
                &targets.direct.default_view,
                &targets.history.default_view,
                &pipeline.linear_sampler,
            )),
        );
        draw(
            &mut ctx,
            "fog_resolve",
            &targets.resolved.default_view,
            true,
            resolve_pipeline,
            view_bind_group,
            &resolve,
            &[fog_index.index(), view_index.index()],
        );
    }

    let composite = device.create_bind_group(
        Some("height_fog_bind_group"),
        &pipeline_cache.get_bind_group_layout(&pipeline.composite_layouts[ms]),
        &BindGroupEntries::sequential((
            fog_binding,
            depth_view,
            &constants.0.default_view,
            &targets.resolved.default_view,
            &atmosphere.aerial_view_lut.default_view,
            &pipeline.linear_sampler,
        )),
    );
    draw(
        &mut ctx,
        "height_fog",
        target.main_texture_view(),
        false,
        composite_pipeline,
        view_bind_group,
        &composite,
        &[fog_index.index()],
    );
}
