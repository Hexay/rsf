//! Auto-exposure metering on the GPU: a compute pass bins the camera's HDR target (before post,
//! so independent of the exposure applied) into `BINS` log2-luminance bins, and the histogram is
//! read back asynchronously (`Readback`, a frame or two of latency). `exposure` turns the latest
//! histogram into RRP's average luminance.

use super::post::RustPost;
use bevy::asset::{Handle, RenderAssetUsages, uuid_handle};
use bevy::core_pipeline::fullscreen_material::fullscreen_material_system;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{storage_buffer_sized, texture_2d};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::storage::{GpuShaderBuffer, ShaderBuffer};
use bevy::render::view::{ExtractedView, ViewTarget};
use bevy::render::{RenderApp, RenderStartup};
use bevy::shader::Shader;
use std::num::NonZero;
use std::sync::{Arc, Mutex};

pub const BINS: usize = 128;
/// Histogram range in log2 luminance.
pub const LOG_MIN: f32 = -9.0;
pub const LOG_MAX: f32 = 9.0;

// UUID range ...7acx is the lighting module's.
const SHADER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7ac1");

/// The histogram buffer and the latest histogram read back from it.
#[derive(Resource, Clone)]
pub struct Meter {
    buffer: Handle<ShaderBuffer>,
    latest: Arc<Mutex<Option<[u32; BINS]>>>,
}

impl ExtractResource<RenderApp> for Meter {
    type Source = Self;

    fn extract_resource(source: &Self) -> Self {
        source.clone()
    }
}

impl Meter {
    /// The newest histogram since the last call.
    pub fn take(&self) -> Option<[u32; BINS]> {
        self.latest.lock().ok().and_then(|mut l| l.take())
    }
}

pub struct MeteringPlugin;

impl Plugin for MeteringPlugin {
    fn build(&self, app: &mut App) {
        let _ = app.world_mut().resource_mut::<Assets<Shader>>().insert(
            &SHADER,
            Shader::from_wgsl(
                include_str!("../../assets/shaders/rsf_meter.wgsl"),
                "embedded://rsf_game/rsf_meter.wgsl",
            ),
        );
        let mut buffer = ShaderBuffer::with_size((BINS * 4) as u64, RenderAssetUsages::RENDER_WORLD);
        buffer.label = "rsf exposure histogram".into();
        let buffer = app.world_mut().resource_mut::<Assets<ShaderBuffer>>().add(buffer);
        let meter = Meter {
            buffer: buffer.clone(),
            latest: Arc::default(),
        };
        let slot = meter.latest.clone();
        app.insert_resource(meter)
            .add_plugins(ExtractResourcePlugin::<Meter>::default());
        app.world_mut().spawn(Readback::buffer(buffer)).observe(
            move |done: On<ReadbackComplete>| {
                if done.data.len() >= BINS * 4
                    && let Ok(mut l) = slot.lock()
                {
                    let mut bins = [0u32; BINS];
                    for (b, w) in bins.iter_mut().zip(done.data.as_chunks::<4>().0) {
                        *b = u32::from_le_bytes(*w);
                    }
                    *l = Some(bins);
                }
            },
        );
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app.add_systems(RenderStartup, init_pipeline).add_systems(
            Core3d,
            meter_histogram
                .in_set(Core3dSystems::PostProcess)
                .before(fullscreen_material_system::<RustPost>),
        );
    }
}

#[derive(Resource)]
struct MeterPipeline {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedComputePipelineId,
}

fn init_pipeline(mut commands: Commands, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "rsf_meter_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                storage_buffer_sized(false, NonZero::<u64>::new((BINS * 4) as u64)),
            ),
        ),
    );
    let pipeline = cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("rsf_meter".into()),
        layout: vec![layout.clone()],
        shader: SHADER,
        entry_point: Some("main".into()),
        ..default()
    });
    commands.insert_resource(MeterPipeline { layout, pipeline });
}

fn meter_histogram(
    view: ViewQuery<(&ViewTarget, &ExtractedView), With<RustPost>>,
    pipeline: Option<Res<MeterPipeline>>,
    cache: Res<PipelineCache>,
    meter: Option<Res<Meter>>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    mut ctx: RenderContext,
) {
    let (target, extracted) = view.into_inner();
    let (Some(pipeline), Some(meter)) = (pipeline, meter) else {
        return;
    };
    let (Some(compute), Some(buffer)) = (
        cache.get_compute_pipeline(pipeline.pipeline),
        buffers.get(&meter.buffer),
    ) else {
        return;
    };
    let bind_group = ctx.render_device().create_bind_group(
        "rsf_meter",
        &cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((
            target.main_texture_view(),
            buffer.buffer.as_entire_buffer_binding(),
        )),
    );
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(ctx.command_encoder(), "rsf_meter");
    let encoder = ctx.command_encoder();
    encoder.clear_buffer(&buffer.buffer, 0, None);
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("rsf_meter"),
            timestamp_writes: None,
        });
        pass.set_pipeline(compute);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(
            extracted.viewport.z.div_ceil(16),
            extracted.viewport.w.div_ceil(16),
            1,
        );
    }
    span.end(ctx.command_encoder());
}
