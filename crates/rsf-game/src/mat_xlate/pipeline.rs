//! A source's pipeline for one vertex layout and winding: the G-buffer pass into vanilla's four
//! targets, or a forward pass into the view's colour target with the pass's own blend and
//! depth state.

use super::cache::Gpu;
use super::source::Source;
use super::{pack, streams, vertex};
use bevy::mesh::MeshVertexBufferLayoutRef;
use rsf_shader_xlate::gpu::{PassPipeline, Raster, wgpu};

/// Runs `f` and returns its value, or the validation error it raised on the device.
pub fn scoped<T>(device: &wgpu::Device, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let out = f();
    match bevy::tasks::block_on(scope.pop()) {
        Some(e) => Err(e.to_string()),
        None => out,
    }
}

/// `layout`: the mesh's, or None for the skinning pre-pass's buffer.
pub fn build(source: &Source, gpu: &Gpu<'_>, layout: Option<&MeshVertexBufferLayoutRef>, flipped: bool) -> Result<PassPipeline, String> {
    let feed = match layout {
        Some(layout) => vertex::feed(&source.pass.vs, layout)?,
        None => vertex::skinned(),
    };
    let (cull, front_face) = streams::winding(source.cull, flipped);
    let forward = source.forward.as_ref();
    let raster = Raster {
        vertex: Some(feed.as_feed()),
        depth: Some(wgpu::DepthStencilState {
            format: gpu.depth_format,
            depth_write_enabled: Some(forward.is_none_or(|f| f.depth_write)),
            depth_compare: Some(forward.map_or(wgpu::CompareFunction::GreaterEqual, |f| f.depth_compare)),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        cull,
        front_face,
        blend: forward.map(|f| (f.blend, f.write_mask)),
    };
    let targets = match forward {
        Some(_) => &[gpu.color_format][..],
        None => &pack::TARGETS[..],
    };
    scoped(gpu.device, || {
        PassPipeline::with_raster(gpu.device, (*source.pass).clone(), targets, &raster, &gpu.caps, false, &source.label)
    })
}
