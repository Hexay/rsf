//! The grass pipeline: bevy_pbr's mesh pipeline specialization (view bindings, lights, shadows,
//! MSAA, tonemapping) with our shader, an instance vertex buffer, and our material bind group
//! in place of the mesh bind group (instances carry their own transforms).

use crate::grass::place::GrassInstance;
use bevy::asset::{Handle, uuid_handle};
use bevy::mesh::{MeshVertexBufferLayoutRef, VertexBufferLayout};
use bevy::pbr::{MeshPipeline, MeshPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::binding_types::{
    sampler, texture_2d, uniform_buffer_sized,
};
use bevy::render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntries, Face, RenderPipelineDescriptor, Sampler,
    SamplerBindingType, SamplerDescriptor, ShaderStages, SpecializedMeshPipeline,
    SpecializedMeshPipelineError, TextureSampleType, VertexAttribute, VertexFormat,
    VertexStepMode,
};
use bevy::render::renderer::RenderDevice;
use bevy::shader::Shader;
use std::num::NonZeroU64;

pub const SHADER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a61");

/// Group 2: params, albedo, normal, extra map, sampler.
pub const MATERIAL_GROUP: usize = 2;
/// Instance attributes start past bevy's mesh locations (0-7).
const FIRST_LOCATION: u32 = 8;
/// Where the forward and the G-buffer pipeline differ (`deferred`).
pub const RRP_DEFERRED: &str = "RRP_DEFERRED";

pub fn insert_grass_shader(shaders: &mut Assets<Shader>) {
    // Uuid handles never fail to insert.
    let _ = shaders.insert(
        &SHADER,
        Shader::from_wesl(
            include_str!("../../../assets/shaders/rust_grass.wesl"),
            "embedded://rsf_game/rust_grass.wesl",
        ),
    );
}

#[derive(Resource, Clone)]
pub struct GrassPipeline {
    pub mesh_pipeline: MeshPipeline,
    pub material_layout: BindGroupLayoutDescriptor,
    pub sampler: Sampler,
}

pub fn init_grass_pipeline(
    mut commands: Commands,
    mesh_pipeline: Res<MeshPipeline>,
    device: Res<RenderDevice>,
) {
    let material_layout = BindGroupLayoutDescriptor::new(
        "grass_material_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::VERTEX_FRAGMENT,
            (
                uniform_buffer_sized(false, NonZeroU64::new(size_of::<crate::grass::GrassParams>() as u64)),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    let sampler = device.create_sampler(&SamplerDescriptor {
        address_mode_u: bevy::render::render_resource::AddressMode::Repeat,
        address_mode_v: bevy::render::render_resource::AddressMode::Repeat,
        mag_filter: bevy::render::render_resource::FilterMode::Linear,
        min_filter: bevy::render::render_resource::FilterMode::Linear,
        mipmap_filter: bevy::render::render_resource::MipmapFilterMode::Linear,
        anisotropy_clamp: 8,
        ..default()
    });
    commands.insert_resource(GrassPipeline {
        mesh_pipeline: mesh_pipeline.clone(),
        material_layout,
        sampler,
    });
}

/// `GrassInstance` as vertex attributes: pos+rotation, up+scale+rand, density+index+dist, tint.
fn instance_layout() -> VertexBufferLayout {
    let f4 = VertexFormat::Float32x4.size();
    let attr = |i: u32, format, offset| VertexAttribute {
        format,
        offset,
        shader_location: FIRST_LOCATION + i,
    };
    VertexBufferLayout {
        array_stride: size_of::<GrassInstance>() as u64,
        step_mode: VertexStepMode::Instance,
        attributes: vec![
            attr(0, VertexFormat::Float32x4, 0),
            attr(1, VertexFormat::Float32x4, f4),
            attr(2, VertexFormat::Float32x3, 2 * f4),
            attr(3, VertexFormat::Unorm8x4, 2 * f4 + 12),
        ],
    }
}

impl SpecializedMeshPipeline for GrassPipeline {
    type Key = MeshPipelineKey;

    fn specialize(
        &self,
        key: Self::Key,
        layout: &MeshVertexBufferLayoutRef,
    ) -> Result<RenderPipelineDescriptor, SpecializedMeshPipelineError> {
        let mut d = self.mesh_pipeline.specialize(key, layout)?;
        d.label = Some("grass_pipeline".into());
        d.vertex.shader = SHADER;
        d.vertex.buffers.push(instance_layout());
        d.layout.truncate(MATERIAL_GROUP);
        d.layout.push(self.material_layout.clone());
        // Core/Foliage `_FaceCulling` defaults to Off.
        d.primitive.cull_mode = None::<Face>;
        if let Some(f) = d.fragment.as_mut() {
            f.shader = SHADER;
        }
        Ok(d)
    }
}
