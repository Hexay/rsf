//! The sky dome's volumetric-cloud inputs (`rust_clouds_composite.wesl`): the composite's
//! uniform and the one-float4 cloud ambient buffer. Always compiled so the dome's bindings are
//! stable; `super::clouds` (feature `clouds`) fills them, and with `misc.x` 0 the dome draws the
//! plain sky.

use bevy::asset::{Assets, Handle, uuid_handle};
use bevy::math::Vec4;
use bevy::render::render_resource::ShaderType;
use bevy::render::storage::ShaderBuffer;
use bevy::shader::Shader;

/// Handle range ...7a4x is the clouds' (shader handle UUIDs collide silently).
pub const COMPOSITE_SHADER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a47");

#[derive(Clone, Copy, Default, Debug, ShaderType)]
pub struct CloudCompositeUniform {
    /// x enabled, y TOD lerp, zw cloud texture size.
    pub misc: Vec4,
    pub scale: Vec4,
    pub flags: Vec4,
}

/// `_CloudAmbientLight`: one float4 the ambient kernel writes.
pub fn ambient_buffer() -> ShaderBuffer {
    ShaderBuffer::from(vec![Vec4::ZERO])
}

pub fn insert_composite_shader(shaders: &mut Assets<Shader>) {
    // Uuid handles never fail to insert.
    let _ = shaders.insert(
        &COMPOSITE_SHADER,
        Shader::from_wesl(
            include_str!("../../assets/shaders/rust_clouds_composite.wesl"),
            "embedded://rsf_game/rust_clouds_composite.wesl",
        ),
    );
}
