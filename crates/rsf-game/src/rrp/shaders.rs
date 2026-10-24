//! The RRP shader modules under fixed handles (UUID range ...7a9x is reserved for them: shader
//! handle UUIDs collide silently) and embedded paths = WESL modules `rsf_game::<stem>`.

use bevy::asset::{Assets, Handle, uuid_handle};
use bevy::shader::Shader;

pub const GBUFFER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a91");
pub const BINDINGS: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a92");
pub const INDIRECT: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a93");
pub const DIRECT: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a94");
pub const LIGHTING: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a95");
pub const COPY: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a96");
pub const SHADOW: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a97");
pub const CASTER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a98");

const SHADERS: [(Handle<Shader>, &str, &str); 8] = [
    (
        GBUFFER,
        "embedded://rsf_game/rrp_gbuffer.wesl",
        include_str!("../../assets/shaders/rrp_gbuffer.wesl"),
    ),
    (
        BINDINGS,
        "embedded://rsf_game/rrp_bindings.wesl",
        include_str!("../../assets/shaders/rrp_bindings.wesl"),
    ),
    (
        INDIRECT,
        "embedded://rsf_game/rrp_indirect.wesl",
        include_str!("../../assets/shaders/rrp_indirect.wesl"),
    ),
    (
        DIRECT,
        "embedded://rsf_game/rrp_direct.wesl",
        include_str!("../../assets/shaders/rrp_direct.wesl"),
    ),
    (
        LIGHTING,
        "embedded://rsf_game/rrp_lighting.wesl",
        include_str!("../../assets/shaders/rrp_lighting.wesl"),
    ),
    (
        COPY,
        "embedded://rsf_game/rrp_copy.wesl",
        include_str!("../../assets/shaders/rrp_copy.wesl"),
    ),
    (
        SHADOW,
        "embedded://rsf_game/rrp_shadow.wesl",
        include_str!("../../assets/shaders/rrp_shadow.wesl"),
    ),
    (
        CASTER,
        "embedded://rsf_game/rrp_caster.wesl",
        include_str!("../../assets/shaders/rrp_caster.wesl"),
    ),
];

/// Registers every RRP module. Always needed: `rust_surface.wesl` imports `rrp_gbuffer`, also on
/// the PBR path.
pub fn insert_rrp_shaders(shaders: &mut Assets<Shader>) {
    for (handle, path, source) in SHADERS {
        // Uuid handles never fail to insert.
        let _ = shaders.insert(&handle, Shader::from_wesl(source, path));
    }
}
