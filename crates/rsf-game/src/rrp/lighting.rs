//! Render-world half of the RRP path: our fullscreen deferred lighting pipeline (bevy's mesh
//! view bind groups for view, lights, shadow maps and the G-buffer; group 2 = `RrpParams`, depth,
//! LUTs, sky probe, samplers), specialized per view key, run in `Core3d` before bevy's forward
//! opaque pass.
//! Bevy's own deferred lighting is skipped for our camera.

use super::inputs::RrpInputs;
use super::{ProbeCamera, RrpCamera, shaders};
use bevy::core_pipeline::core_3d::main_opaque_pass_3d;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::pbr::deferred::SkipDeferredLighting;
use bevy::pbr::{
    MeshPipeline, MeshPipelineKey, MeshPipelineSystems, MeshViewBindGroup, ViewKeyCache,
};
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{
    sampler, texture_2d, texture_cube, texture_depth_2d, uniform_buffer,
};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::sync_world::RenderEntity;
use bevy::render::texture::{FallbackImage, GpuImage};
use bevy::render::view::{ExtractedView, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::ShaderDefVal;

#[derive(Resource)]
pub struct RrpLightingPipeline {
    mesh_pipeline: MeshPipeline,
    layout: BindGroupLayoutDescriptor,
    lut_sampler: Sampler,
    cube_sampler: Sampler,
    /// Point sampler for the shadow blocker search's gathers.
    gather_sampler: Sampler,
}

/// The view's specialized pipeline and group 2, rebuilt every frame.
#[derive(Component)]
pub struct RrpView {
    pipeline: CachedRenderPipelineId,
    bind_group: BindGroup,
}

pub fn add_render_systems(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<SpecializedRenderPipelines<RrpLightingPipeline>>()
        .add_systems(RenderStartup, init_pipeline.after(MeshPipelineSystems))
        .add_systems(ExtractSchedule, skip_bevy_deferred_lighting)
        .add_systems(Render, prepare_views.in_set(RenderSystems::PrepareBindGroups))
        .add_systems(
            Core3d,
            rrp_lighting
                .before(main_opaque_pass_3d)
                .in_set(Core3dSystems::MainPass),
        );
}

type LitCamera = Or<(With<RrpCamera>, With<ProbeCamera>)>;

fn skip_bevy_deferred_lighting(mut commands: Commands, cams: Extract<Query<RenderEntity, LitCamera>>) {
    for e in &cams {
        commands.entity(e).insert(SkipDeferredLighting);
    }
}

fn init_pipeline(mut commands: Commands, mesh_pipeline: Res<MeshPipeline>, device: Res<RenderDevice>) {
    let filtered = TextureSampleType::Float { filterable: true };
    let layout = BindGroupLayoutDescriptor::new(
        "rrp_lighting_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                uniform_buffer::<super::inputs::RrpParams>(false),
                texture_depth_2d(),
                texture_2d(filtered),
                texture_2d(filtered),
                texture_cube(filtered),
                sampler(SamplerBindingType::Filtering),
                sampler(SamplerBindingType::Filtering),
                sampler(SamplerBindingType::NonFiltering),
            ),
        ),
    );
    let linear = SamplerDescriptor {
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        mipmap_filter: MipmapFilterMode::Linear,
        ..default()
    };
    commands.insert_resource(RrpLightingPipeline {
        mesh_pipeline: mesh_pipeline.clone(),
        layout,
        lut_sampler: device.create_sampler(&linear),
        cube_sampler: device.create_sampler(&linear),
        gather_sampler: device.create_sampler(&SamplerDescriptor::default()),
    });
}

impl SpecializedRenderPipeline for RrpLightingPipeline {
    type Key = MeshPipelineKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        let mut defs: Vec<ShaderDefVal> = vec!["DEFERRED_PREPASS".into()];
        if self.mesh_pipeline.binding_arrays_are_usable {
            defs.push("MULTIPLE_LIGHT_PROBES_IN_ARRAY".into());
        }
        let view = self.mesh_pipeline.get_view_layout(key.into());
        RenderPipelineDescriptor {
            label: Some("rrp_lighting_pipeline".into()),
            layout: vec![
                view.main_layout.clone(),
                view.binding_array_layout.clone(),
                self.layout.clone(),
            ],
            vertex: VertexState {
                shader: shaders::LIGHTING,
                shader_defs: defs.clone(),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: shaders::LIGHTING,
                shader_defs: defs,
                targets: vec![Some(ColorTargetState {
                    format: key.target_format(),
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "render system with many inputs")]
fn prepare_views(
    mut commands: Commands,
    pipeline: Res<RrpLightingPipeline>,
    mut pipelines: ResMut<SpecializedRenderPipelines<RrpLightingPipeline>>,
    cache: Res<PipelineCache>,
    keys: Res<ViewKeyCache>,
    inputs: Option<Res<RrpInputs>>,
    images: Res<RenderAssets<GpuImage>>,
    fallback: Res<FallbackImage>,
    device: Res<RenderDevice>,
    views: Query<(Entity, &ExtractedView, &ViewDepthStencilTexture, Has<ProbeCamera>), LitCamera>,
) {
    let Some(inputs) = inputs else { return };
    let image = |h: &Option<Handle<Image>>| h.as_ref().and_then(|h| images.get(h));
    let pfgd = image(&inputs.pfgd).map_or(&fallback.d2.texture_view, |i| &i.texture_view);
    let brdf = image(&inputs.env_brdf).map_or(&fallback.d2.texture_view, |i| &i.texture_view);
    let cube = image(&inputs.sky_cube).map_or(&fallback.cube.texture_view, |i| &i.texture_view);
    let Some(params) = params_buffer(&device, &inputs.params) else {
        return;
    };
    // Probe faces get no cascades of their own (`crate::probe` empties their caster lists).
    let mut unshadowed = inputs.params;
    unshadowed.sun_color.w = 0.0;
    let probe_params = views
        .iter()
        .any(|v| v.3)
        .then(|| params_buffer(&device, &unshadowed))
        .flatten();
    let layout = cache.get_bind_group_layout(&pipeline.layout);
    for (e, view, depth, probe) in &views {
        let params = match (&probe_params, probe) {
            (Some(p), true) => p,
            _ => &params,
        };
        let Some(&key) = keys.get(&view.retained_view_entity) else {
            continue;
        };
        let depth_view = depth.texture().create_view(&TextureViewDescriptor {
            aspect: TextureAspect::DepthOnly,
            ..default()
        });
        let bind_group = device.create_bind_group(
            "rrp_lighting",
            &layout,
            &BindGroupEntries::sequential((
                params.as_entire_binding(),
                &depth_view,
                pfgd,
                brdf,
                cube,
                &pipeline.lut_sampler,
                &pipeline.cube_sampler,
                &pipeline.gather_sampler,
            )),
        );
        commands.entity(e).insert(RrpView {
            pipeline: pipelines.specialize(&cache, &pipeline, key),
            bind_group,
        });
    }
}

fn params_buffer(device: &RenderDevice, params: &super::inputs::RrpParams) -> Option<Buffer> {
    let mut bytes = encase::UniformBuffer::new(Vec::<u8>::new());
    bytes.write(params).ok()?;
    Some(device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("rrp params"),
        contents: bytes.as_ref(),
        usage: BufferUsages::UNIFORM,
    }))
}

pub fn rrp_lighting(
    view: ViewQuery<(&MeshViewBindGroup, &ViewTarget, &RrpView)>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (mesh_view, target, rrp) = view.into_inner();
    let Some(pipeline) = cache.get_render_pipeline(rrp.pipeline) else {
        return;
    };
    let diagnostics = ctx.diagnostic_recorder();
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("rrp_deferred_lighting"),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.pass_span(&mut pass, "rrp_deferred_lighting");
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, &mesh_view.main, &mesh_view.main_offsets);
    pass.set_bind_group(1, &mesh_view.binding_array, &[]);
    pass.set_bind_group(2, &rrp.bind_group, &[]);
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}
