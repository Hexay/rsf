//! What the translated nodes share: the device as the cache sees it, a view's constants, and
//! a ready draw's geometry (Bevy's mesh slabs, or the skinning pre-pass's vertices).

use super::cache::{Cache, Gpu, Item, Ready};
use super::defaults::Defaults;
use super::extract::Extracted;
use super::globals::ViewConstants;
use super::skin::Skins;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::mesh::allocator::{MeshAllocator, MeshBufferSlice};
use bevy::render::mesh::{RenderMesh, RenderMeshBufferInfo};
use bevy::render::render_asset::RenderAssets;
use bevy::render::renderer::{RenderAdapterInfo, RenderDevice, RenderQueue};
use bevy::render::texture::GpuImage;
use bevy::render::view::ExtractedView;
use rsf_shader_xlate::gpu::{Caps, wgpu};

/// DX12 would compile with FXC (`Caps::dx12_fxc`).
#[derive(Resource, Clone, Copy)]
pub struct Dx12Fxc(pub bool);

#[derive(SystemParam)]
pub struct Device<'w> {
    device: Res<'w, RenderDevice>,
    queue: Res<'w, RenderQueue>,
    adapter: Res<'w, RenderAdapterInfo>,
    fxc: Res<'w, Dx12Fxc>,
    images: Res<'w, RenderAssets<GpuImage>>,
}

impl Device<'_> {
    /// `formats`: the view's depth and colour targets.
    pub fn gpu<'a>(&'a self, defaults: &'a Defaults, (depth_format, color_format): (wgpu::TextureFormat, wgpu::TextureFormat)) -> Gpu<'a> {
        Gpu {
            device: self.device.wgpu_device(),
            queue: &self.queue,
            caps: Caps {
                backend: self.adapter.backend,
                passthrough: self.adapter.backend == wgpu::Backend::Vulkan
                    && self.device.features().contains(wgpu::Features::PASSTHROUGH_SHADERS),
                dx12_fxc: self.fxc.0,
            },
            images: &self.images,
            defaults,
            depth_format,
            color_format,
        }
    }
}

/// `far`: the far clip vanilla's camera of this view has.
pub fn view_constants(view: &ExtractedView, size: (u32, u32), far: f32, extracted: &Extracted) -> ViewConstants {
    let world_from_view = view.world_from_view.to_matrix();
    let clip_from_world = view.clip_from_world.unwrap_or_else(|| view.clip_from_view * world_from_view.inverse());
    ViewConstants::new(clip_from_world, world_from_view, view.clip_from_view, size, far, extracted.frame)
}

#[derive(SystemParam)]
pub struct Geometry<'w> {
    meshes: Res<'w, RenderAssets<RenderMesh>>,
    allocator: Res<'w, MeshAllocator>,
    skins: Res<'w, Skins>,
}

/// A draw with its pipeline, bind groups and buffers.
pub struct Drawable<'a> {
    ready: Ready,
    mesh: &'a RenderMesh,
    vertices: MeshBufferSlice<'a>,
    indices: Option<MeshBufferSlice<'a>>,
    skinned: Option<&'a wgpu::Buffer>,
}

impl Geometry<'_> {
    /// `item` ready to draw in `view`; None while something of it is missing.
    pub fn drawable<'a>(&'a self, cache: &mut Cache, gpu: &Gpu<'_>, view: (Entity, &ViewConstants), item: &Item) -> Option<Drawable<'a>> {
        let mesh = self.meshes.get(item.mesh)?;
        let vertices = self.allocator.mesh_vertex_slice(&item.mesh)?;
        let skinned = match &item.skin {
            Some(_) => Some(self.skins.vertices(item.entity, cache.frame)?),
            None => None,
        };
        Some(Drawable {
            ready: cache.ready(gpu, view, item, mesh)?,
            mesh,
            vertices,
            indices: self.allocator.mesh_index_slice(&item.mesh),
            skinned,
        })
    }
}

impl Drawable<'_> {
    pub fn draw(&self, rp: &mut wgpu::RenderPass<'_>) {
        let r = &self.ready;
        rp.set_pipeline(r.pipeline.pipeline());
        rp.set_bind_group(0, &r.groups[0], &[]);
        rp.set_bind_group(1, &r.groups[1], &[]);
        let slab: &wgpu::Buffer = self.vertices.buffer;
        rp.set_vertex_buffer(0, self.skinned.unwrap_or(slab).slice(..));
        if let Some(constant) = r.pipeline.vertex_defaults() {
            rp.set_vertex_buffer(1, constant.slice(..));
        }
        // The pre-pass's buffer starts at the submesh's first vertex.
        let base = if self.skinned.is_some() { 0 } else { self.vertices.range.start };
        match (&self.mesh.buffer_info, &self.indices) {
            (RenderMeshBufferInfo::Indexed { count, index_format }, Some(indices)) => {
                let index_buffer: &wgpu::Buffer = indices.buffer;
                rp.set_index_buffer(index_buffer.slice(..), *index_format);
                let first = indices.range.start;
                rp.draw_indexed(first..first + count, base as i32, 0..1); // as-ok: base vertex
            }
            (RenderMeshBufferInfo::NonIndexed, _) => rp.draw(base..base + self.vertices.range.len() as u32, 0..1),
            (RenderMeshBufferInfo::Indexed { .. }, None) => {}
        }
    }
}
