/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The height-fog pass: a fullscreen pass after the main pass (the sky and
//! aerial perspective are already in the image) that integrates the fog
//! along each view ray and blends `inscatter + scene × transmittance` over
//! the scene, the same composition Bevy's volumetric fog uses.
//!
//! It binds the mesh view bind group (lights, shadow cascades, the
//! atmosphere's transmittance LUT, the view) like `bevy_pbr`'s volumetric
//! fog, plus its own group: the fog uniform, the depth buffer and the
//! atmosphere's sky cubemap for ambient light.

use bevy::{
    camera::Camera3dDepthTextureUsage,
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d},
    light::GeneratedEnvironmentMapLight,
    pbr::{
        MeshPipelineSystems, MeshPipelineViewLayoutKey, MeshPipelineViewLayouts, MeshViewBindGroup,
        ViewKeyCache,
    },
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems,
        diagnostic::RecordDiagnostics,
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_asset::RenderAssets,
        render_resource::{
            binding_types::{
                sampler, texture_2d, texture_cube, texture_depth_2d, texture_depth_2d_multisampled,
                uniform_buffer,
            },
            *,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        sync_world::RenderEntity,
        texture::GpuImage,
        view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget},
    },
};

use crate::sky::clouds::{CloudShadowGpu, CloudShadowLights};

const SHADER: &str = "shaders/sky/fog.wesl";

/// The fog pass in the `Core3d` schedule, for passes that must draw before
/// it (the clouds: mist and haze lie in front of them).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FogPass;

/// The fog medium and quality on a camera, as the shader reads it. Inserted
/// and kept up to date by `sky::fog` from [`super::FogState`]; removing it
/// turns the pass off.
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
    /// Sky light relative to the atmosphere's clear-sky cubemap.
    pub sky_light_scale: f32,
    /// Distance covered by shadow cascades; shafts are traced inside it.
    pub shadow_distance: f32,
    pub near_steps: u32,
    pub far_steps: u32,
}

/// The atmosphere's sky cubemap for this view (unfiltered radiance).
#[derive(Component)]
struct FogSkyMap(AssetId<Image>);

#[derive(Component)]
struct FogPipelineId(CachedRenderPipelineId);

#[derive(Resource)]
struct FogPipeline {
    mesh_view_layouts: MeshPipelineViewLayouts,
    /// Indexed by "multisampled depth".
    layouts: [BindGroupLayoutDescriptor; 2],
    sampler: Sampler,
    shader: Handle<Shader>,
    fullscreen: FullscreenShader,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FogPipelineKey {
    view_key: MeshPipelineViewLayoutKey,
    target_format: TextureFormat,
}

pub(super) fn build(app: &mut App) {
    app.add_plugins((
        ExtractComponentPlugin::<HeightFog>::default(),
        UniformComponentPlugin::<HeightFog>::default(),
    ))
    .add_observer(make_depth_readable);

    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<SpecializedRenderPipelines<FogPipeline>>()
        .add_systems(RenderStartup, init_pipeline.after(MeshPipelineSystems))
        .add_systems(ExtractSchedule, extract_sky_map)
        .add_systems(Render, prepare_pipelines.in_set(RenderSystems::Prepare))
        .add_systems(
            Core3d,
            height_fog
                .in_set(FogPass)
                .after(Core3dSystems::MainPass)
                .before(Core3dSystems::EarlyPostProcess),
        );
}

/// The pass reads the depth buffer.
fn make_depth_readable(add: On<Add<HeightFog>>, mut cameras: Query<&mut Camera3d>) {
    if let Ok(mut camera) = cameras.get_mut(add.entity) {
        let usages = TextureUsages::from_bits_retain(camera.depth_texture_usages.0)
            | TextureUsages::TEXTURE_BINDING;
        if usages.bits() != camera.depth_texture_usages.0 {
            camera.depth_texture_usages = Camera3dDepthTextureUsage::from(usages);
        }
    }
}

fn extract_sky_map(
    mut commands: Commands,
    cameras: Extract<Query<(RenderEntity, &GeneratedEnvironmentMapLight), With<HeightFog>>>,
) {
    for (entity, light) in &cameras {
        commands
            .entity(entity)
            .insert(FogSkyMap(light.environment_map.id()));
    }
}

fn init_pipeline(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    mesh_view_layouts: Res<MeshPipelineViewLayouts>,
    fullscreen: Res<FullscreenShader>,
    asset_server: Res<AssetServer>,
) {
    let layout = |multisampled: bool| {
        BindGroupLayoutDescriptor::new(
            if multisampled {
                "height_fog_layout_multisampled"
            } else {
                "height_fog_layout"
            },
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    uniform_buffer::<HeightFog>(true),
                    if multisampled {
                        texture_depth_2d_multisampled()
                    } else {
                        texture_depth_2d()
                    },
                    texture_cube(TextureSampleType::Float { filterable: true }),
                    sampler(SamplerBindingType::Filtering),
                    uniform_buffer::<CloudShadowLights>(false),
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    sampler(SamplerBindingType::Filtering),
                ),
            ),
        )
    };
    commands.insert_resource(FogPipeline {
        mesh_view_layouts: mesh_view_layouts.clone(),
        layouts: [layout(false), layout(true)],
        sampler: render_device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        }),
        shader: asset_server.load(SHADER),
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
        RenderPipelineDescriptor {
            label: Some("height_fog_pipeline".into()),
            layout: vec![
                view_layout.main_layout,
                self.layouts[usize::from(multisampled)].clone(),
            ],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs,
                targets: vec![Some(ColorTargetState {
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
                })],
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
        let id = pipelines.specialize(
            &pipeline_cache,
            &pipeline,
            FogPipelineKey {
                view_key: (*mesh_key).into(),
                target_format: view.target_format,
            },
        );
        commands.entity(entity).insert(FogPipelineId(id));
    }
}

/// What the fog pass reads from each view.
type FogView = (
    &'static ViewTarget,
    &'static ViewDepthStencilTexture,
    &'static FogPipelineId,
    &'static DynamicUniformIndex<HeightFog>,
    &'static MeshViewBindGroup,
    &'static Msaa,
    &'static FogSkyMap,
);

fn height_fog(
    view: ViewQuery<FogView>,
    pipeline_cache: Res<PipelineCache>,
    pipeline: Option<Res<FogPipeline>>,
    uniforms: Res<ComponentUniforms<HeightFog>>,
    images: Res<RenderAssets<GpuImage>>,
    cloud_shadows: Option<Res<CloudShadowGpu>>,
    mut ctx: RenderContext,
) {
    // The cloud shadow maps exist from the first rendered frame on.
    let (Some(pipeline), Some(cloud_shadows)) = (pipeline, cloud_shadows) else {
        return;
    };
    let (target, depth, pipeline_id, uniform_index, view_bind_group, msaa, sky_map) =
        view.into_inner();
    let (Some(render_pipeline), Some(uniform), Some(sky), Some(depth_view), Some(shadow_lights)) = (
        pipeline_cache.get_render_pipeline(pipeline_id.0),
        uniforms.uniforms().binding(),
        images.get(sky_map.0),
        depth.attachment.depth_stencil_views().depth_only_view(),
        cloud_shadows.lights.binding(),
    ) else {
        return;
    };
    let multisampled = !matches!(*msaa, Msaa::Off);
    let bind_group = ctx.render_device().create_bind_group(
        Some("height_fog_bind_group"),
        &pipeline_cache.get_bind_group_layout(&pipeline.layouts[usize::from(multisampled)]),
        &BindGroupEntries::sequential((
            uniform,
            depth_view,
            &sky.texture_view,
            &pipeline.sampler,
            shadow_lights,
            &cloud_shadows.views[0],
            &cloud_shadows.views[1],
            &cloud_shadows.sampler,
        )),
    );

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let time_span = diagnostics.time_span(ctx.command_encoder(), "height_fog");
    {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("height_fog_pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: target.main_texture_view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Load,
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_pipeline(render_pipeline);
        pass.set_bind_group(0, &view_bind_group.main, &view_bind_group.main_offsets);
        pass.set_bind_group(1, &bind_group, &[uniform_index.index()]);
        pass.draw(0..3, 0..1);
    }
    time_span.end(ctx.command_encoder());
}
