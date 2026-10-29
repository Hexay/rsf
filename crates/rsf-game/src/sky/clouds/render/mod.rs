//! Render-world half of the clouds: per frame the kernels' bind groups (`bind`) from the
//! extracted uniforms and images, then one Core3d system before the forward opaque pass (where
//! the sky dome composites them) dispatching the weather maps and their fade (when the inputs
//! changed), ambient, cloud shadow, far-field atmosphere and the march, then the history copy
//! and the temporal upscale (`temporal`).

mod bind;
mod pipeline;

use super::uniform::{CloudsUniform, TodUniform, UpscaleUniform, WeatherUniform};
use bevy::core_pipeline::core_3d::main_opaque_pass_3d;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::extract_resource::ExtractResource;
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::storage::ShaderBuffer;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};
use bind::CloudBindGroups;
use pipeline::{CloudPipelines, Kernel};

/// What the render world needs from the main world each frame.
#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
pub struct CloudGpu {
    pub clouds: CloudsUniform,
    pub tod: TodUniform,
    /// Weather kernel inputs in `CloudImages::maps` order.
    pub maps: [WeatherUniform; 4],
    pub lerp_t: f32,
    /// Changes whenever the weather maps must be regenerated.
    pub weather_key: u64,
    pub images: CloudImages,
    pub ambient: Handle<ShaderBuffer>,
    pub upscale: UpscaleUniform,
    /// March output size (texels, one per block).
    pub size: UVec2,
    /// The upscaled cloud image's size.
    pub full: UVec2,
}

#[derive(Clone, Default)]
pub struct CloudImages {
    /// Unfaded maps, in `CloudGpu::maps` order: target, previous, cirrus target, cirrus previous.
    pub maps: [Handle<Image>; 4],
    /// The faded weather and cirrus maps the march reads.
    pub weather: Handle<Image>,
    pub cirrus: Handle<Image>,
    pub shadow: Handle<Image>,
    pub far_field: Handle<Image>,
    /// The march's low-res colour and depth.
    pub cloud: Handle<Image>,
    pub depth: Handle<Image>,
    /// The upscaled image (persists between frames) and its snapshot of last frame.
    pub upscaled: Handle<Image>,
    pub prev: Handle<Image>,
    pub detail_noise: Handle<Image>,
    pub blue_noise: Handle<Image>,
}

pub fn add_render_systems(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<CloudBindGroups>()
        .add_systems(RenderStartup, pipeline::init)
        .add_systems(Render, bind::prepare.in_set(RenderSystems::PrepareBindGroups))
        .add_systems(Core3d, clouds_compute.before(main_opaque_pass_3d).in_set(Core3dSystems::MainPass));
}

fn clouds_compute(
    _view: ViewQuery<(), Without<crate::rrp::ProbeCamera>>,
    bind: Res<CloudBindGroups>,
    pipes: Option<Res<CloudPipelines>>,
    cache: Res<PipelineCache>,
    mut done: Local<Option<u64>>,
    mut ctx: RenderContext,
) {
    let Some(p) = pipes else { return };
    if bind.groups.is_empty() || bind.groups.iter().any(|(k, ..)| p.get(&cache, *k).is_none()) {
        return;
    }
    let maps = *done != Some(bind.weather_key);
    let diagnostics = ctx.diagnostic_recorder();
    let encoder = ctx.command_encoder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(encoder, "clouds");
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("clouds"),
            timestamp_writes: None,
        });
        dispatch(&mut pass, &bind, &p, &cache, |k| k != Kernel::Upscale && (maps || !k.is_weather_map()));
    }
    // Last frame's upscaled image becomes `_PrevOutputImage` before the upscale overwrites it.
    if let Some((upscaled, prev, size)) = &bind.history {
        encoder.copy_texture_to_texture(upscaled.as_image_copy(), prev.as_image_copy(), *size);
    }
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("clouds upscale"),
            timestamp_writes: None,
        });
        dispatch(&mut pass, &bind, &p, &cache, |k| k == Kernel::Upscale);
    }
    span.end(encoder);
    *done = Some(bind.weather_key);
}

/// The groups `want` keeps, in order; `RSF_CLOUDS_SKIP` names kernels to leave out (debugging).
fn dispatch(
    pass: &mut ComputePass,
    bind: &CloudBindGroups,
    p: &CloudPipelines,
    cache: &PipelineCache,
    want: impl Fn(Kernel) -> bool,
) {
    let skip = std::env::var("RSF_CLOUDS_SKIP").unwrap_or_default();
    for (k, group, n) in &bind.groups {
        if !want(*k) || skip.contains(&format!("{k:?}")) {
            continue;
        }
        let Some(pipeline) = p.get(cache, *k) else { continue };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(n[0], n[1], n[2]);
    }
}
