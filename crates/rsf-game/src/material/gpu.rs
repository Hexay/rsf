//! [`Surface`] -> Bevy: a `StandardMaterial` (tint, albedo, uv transform, alpha, culling)
//! extended by [`RustSurface`], whose fragment shader (`assets/shaders/rust_surface*.wesl`) does
//! the Unity-specific inputs. The uniform layout and flag bits (`ext`) must match the shaders.

use super::ext::extension;
use super::surface::{Alpha, Cull, Surface};
use super::vertex::add_extra_uvs;
use crate::terrain::binding::TerrainBinding;
use bevy::asset::{Asset, Assets, Handle, uuid_handle};
use bevy::image::Image;
use bevy::math::{Affine2, Vec2, Vec4};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{
    ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
};
use bevy::prelude::{AlphaMode, Color, StandardMaterial};
use bevy::reflect::TypePath;
use bevy::render::render_resource::{
    AsBindGroup, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::{Shader, ShaderRef};

pub type RustMaterial = ExtendedMaterial<StandardMaterial, RustSurface>;

const SHADER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a11");
const BINDINGS: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a12");
const LAYERS: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a13");
const IO: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a71");
const TERRAIN_SPLAT: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a99");

/// (handle, embedded path = WESL module `rsf_game::<stem>`, source). The terrain splat module is
/// shared with the terrain material (src/terrain/material.rs).
const SHADERS: [(Handle<Shader>, &str, &str); 5] = [
    (
        TERRAIN_SPLAT,
        "embedded://rsf_game/rust_terrain_splat.wesl",
        include_str!("../../assets/shaders/rust_terrain_splat.wesl"),
    ),
    (
        SHADER,
        "embedded://rsf_game/rust_surface.wesl",
        include_str!("../../assets/shaders/rust_surface.wesl"),
    ),
    (
        BINDINGS,
        "embedded://rsf_game/rust_surface_bindings.wesl",
        include_str!("../../assets/shaders/rust_surface_bindings.wesl"),
    ),
    (
        LAYERS,
        "embedded://rsf_game/rust_surface_layers.wesl",
        include_str!("../../assets/shaders/rust_surface_layers.wesl"),
    ),
    (
        IO,
        "embedded://rsf_game/rust_surface_io.wesl",
        include_str!("../../assets/shaders/rust_surface_io.wesl"),
    ),
];

/// Puts the RustSurface shader modules into `shaders` under their fixed handles.
pub fn insert_rust_surface_shaders(shaders: &mut Assets<Shader>) {
    for (handle, path, source) in SHADERS {
        // Uuid handles never fail to insert.
        let _ = shaders.insert(&handle, Shader::from_wesl(source, path));
    }
}

#[derive(ShaderType, Clone, Debug, Default)]
pub struct RustSurfaceUniform {
    pub flags: u32,
    pub layer_count: u32,
    pub vertex_color_mode: u32,
    pub vertex_alpha_mode: u32,
    pub metallic: f32,
    pub smoothness: f32,
    pub normal_scale: f32,
    pub occlusion_strength: f32,
    pub spec_color: Vec4,
    pub misc: Vec4,
    pub emission: Vec4,
    pub emission_st: Vec4,
    pub emission_mask_st: Vec4,
    pub detail_color: Vec4,
    pub detail_st: Vec4,
    pub detail_params: Vec4,
    /// x weight scale (Blend 4-Way's factor + 1, else 1), y falloff (else 1).
    pub detail_weight: Vec4,
    pub detail_mask_st: Vec4,
    pub layer_color: [Vec4; 3],
    pub layer_st: [Vec4; 3],
    pub layer_height_st: [Vec4; 3],
    pub layer_params: [Vec4; 3],
    pub layer_params2: [Vec4; 3],
    pub layer_params3: [Vec4; 3],
    pub translucency: Vec4,
    pub detail2_color: Vec4,
    pub detail2_st: Vec4,
    pub detail2_params: Vec4,
    /// x factor + 1, y falloff, z by direction, w source (0 none, 1 vertex A, 2 vertex R, 3 mask).
    pub terrain_layer: Vec4,
    /// xyz Unity world direction, w mask UV set.
    pub terrain_dir: Vec4,
    pub terrain_mask_st: Vec4,
    pub detail_blend_flags: u32,
    pub flags2: u32,
    pub detail2_blend_flags: u32,
}

pub type Img = Option<Handle<Image>>;

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct RustSurface {
    #[uniform(100)]
    pub params: RustSurfaceUniform,
    #[texture(101)]
    pub normal_map: Img,
    #[texture(102)]
    pub mask_map: Img,
    #[texture(103)]
    pub occlusion_map: Img,
    #[texture(104)]
    pub detail_albedo: Img,
    #[texture(105)]
    pub detail_normal: Img,
    #[texture(106)]
    pub detail_mask: Img,
    #[texture(107)]
    pub translucency_map: Img,
    #[texture(108)]
    pub detail_occlusion: Img,
    #[texture(109)]
    pub layer_albedo_0: Img,
    #[texture(110)]
    pub layer_albedo_1: Img,
    #[texture(111)]
    pub layer_albedo_2: Img,
    #[texture(112)]
    pub layer_normal_0: Img,
    #[texture(113)]
    pub layer_normal_1: Img,
    #[texture(114)]
    pub layer_normal_2: Img,
    #[texture(115)]
    pub layer_mask_0: Img,
    #[texture(116)]
    pub layer_mask_1: Img,
    #[texture(117)]
    pub layer_mask_2: Img,
    #[texture(118)]
    pub layer_height_0: Img,
    #[texture(119)]
    pub layer_height_1: Img,
    #[texture(120)]
    pub layer_height_2: Img,
    #[texture(121)]
    pub emission_map: Img,
    #[texture(122)]
    pub emission_mask: Img,
    #[texture(123)]
    pub detail2_albedo: Img,
    #[texture(124)]
    pub detail2_normal: Img,
    #[texture(125)]
    pub detail2_mask: Img,
    #[texture(126)]
    pub terrain_mask: Img,
    /// The terrain under Terrain Blend meshes; every material binds it (`TerrainBinding`).
    #[storage(130, read_only, visibility(fragment))]
    pub terrain: Handle<ShaderBuffer>,
    #[texture(131, visibility(fragment))]
    #[sampler(132, visibility(fragment))]
    pub terrain_control0: Handle<Image>,
    #[texture(133, visibility(fragment))]
    pub terrain_control1: Handle<Image>,
    #[texture(134, visibility(fragment))]
    pub terrain_biome: Handle<Image>,
    #[texture(135, dimension = "2d_array", visibility(fragment))]
    #[sampler(136, visibility(fragment))]
    pub terrain_albedo: Handle<Image>,
    #[texture(137, dimension = "2d_array", visibility(fragment))]
    pub terrain_normal_array: Handle<Image>,
    #[texture(138, visibility(fragment))]
    pub terrain_normal: Handle<Image>,
}

impl RustSurface {
    /// Terrain Blend with its terrain layer on: samples the terrain binding.
    pub fn melds_terrain(&self) -> bool {
        super::ext::melds_terrain(&self.params)
    }
}

impl MaterialExtension for RustSurface {
    fn vertex_shader() -> ShaderRef {
        IO.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    // The RRP path's G-buffer write: the same shaders under PREPASS_PIPELINE (src/rrp/).
    fn deferred_vertex_shader() -> ShaderRef {
        IO.into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    // Only shadow views run it (src/rrp/caster.rs).
    fn prepass_vertex_shader() -> ShaderRef {
        crate::rrp::CASTER_SHADER.into()
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        add_extra_uvs(&IO, descriptor, layout)?;
        crate::rrp::caster::specialize(descriptor, layout, key.mesh_key)
    }
}

/// The Bevy material for a surface. `white` stands in for a missing albedo so every map has the
/// albedo slot's sampler to borrow (see the shader's `smp`).
pub fn rust_material(
    s: &Surface,
    image: &dyn Fn(usize) -> Handle<Image>,
    white: &Handle<Image>,
    terrain: &TerrainBinding,
) -> RustMaterial {
    let img = |i: Option<usize>| i.map(image);
    let [r, g, b, a] = s.tint;
    let mut base = StandardMaterial {
        base_color: Color::srgba(r, g, b, a),
        base_color_texture: Some(img(s.albedo.map(|t| t.image)).unwrap_or_else(|| white.clone())),
        uv_transform: Affine2::from_scale_angle_translation(
            Vec2::new(s.main_st[0], s.main_st[1]),
            0.0,
            Vec2::new(s.main_st[2], s.main_st[3]),
        ),
        alpha_mode: match s.alpha {
            Alpha::Opaque => AlphaMode::Opaque,
            Alpha::Mask(c) => AlphaMode::Mask(c),
            Alpha::Blend => AlphaMode::Blend,
            Alpha::Premultiplied => AlphaMode::Premultiplied,
            Alpha::Additive => AlphaMode::Add,
        },
        reflectance: s.reflectance,
        diffuse_transmission: s.translucency,
        ..Default::default()
    };
    match s.cull {
        Cull::Off => {
            base.cull_mode = None;
            base.double_sided = true;
        }
        Cull::Front => base.cull_mode = Some(Face::Front),
        Cull::Back => base.cull_mode = Some(Face::Back),
    }
    let mut extension = extension(s, &img);
    terrain.bind(&mut extension);
    ExtendedMaterial { base, extension }
}
