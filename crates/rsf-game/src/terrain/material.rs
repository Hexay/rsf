//! The terrain material: `StandardMaterial` (lighting; its base texture is the alpha map, so
//! holes cut through the prepass and shadows too) extended by [`TerrainSplat`], whose fragment
//! shader (`assets/shaders/rust_terrain.wesl` over `rust_terrain_splat.wesl`) height-blends the
//! eight splat layers of the client's terrain texture arrays by the control maps, tinted and
//! coated per biome. Its data is the shared [`TerrainBinding`]; the uniform layout must match
//! the shader.

use super::binding::TerrainBinding;
use super::config::TerrainLook;
use super::splat::LayerImages;
use bevy::asset::{Asset, Assets, Handle, uuid_handle};
use bevy::image::Image;
use bevy::math::Vec4;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::{AlphaMode, Color, Resource, StandardMaterial};
use bevy::reflect::TypePath;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::{Shader, ShaderRef};

pub type TerrainMaterial = ExtendedMaterial<StandardMaterial, TerrainSplat>;

const SHADER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a21");

pub fn insert_terrain_shader(shaders: &mut Assets<Shader>) {
    // Uuid handles never fail to insert.
    let _ = shaders.insert(
        &SHADER,
        Shader::from_wesl(
            include_str!("../../assets/shaders/rust_terrain.wesl"),
            "embedded://rsf_game/rust_terrain.wesl",
        ),
    );
}

#[derive(ShaderType, Clone, Debug)]
pub struct TerrainUniform {
    /// Per layer: x 1/tiling, y blend factor, z blend falloff, w smoothness multiplier.
    pub layer: [Vec4; 8],
    /// Per layer: x UV-mix multiplier, y start (m), z 1/distance, w metallic.
    pub uvmix: [Vec4; 8],
    /// Per layer: x F0 (`_LayerN_SpecularReflectivity` x 0.08).
    pub f0: [Vec4; 8],
    /// Per layer and biome (`layer * 5 + biome`): linear tint.
    pub tint: [Vec4; 40],
    /// Per layer and biome: overlay linear rgb, a strength.
    pub overlay: [Vec4; 40],
    /// Per layer and biome: overlay smoothness, normal intensity, blend factor, falloff.
    pub overlay_params: [Vec4; 40],
    /// Fallback linear albedo, a smoothness.
    pub fallback: Vec4,
    /// x 1 when the arrays are bound (else flat tints), y slices in the arrays, z half the map
    /// size (`-Terrain_Position.x`; 0 = no terrain), w fallback metallic.
    pub misc: Vec4,
}

/// Bindings 130..138 as `rust_terrain_splat.wesl` declares them (RustSurface binds the same).
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct TerrainSplat {
    #[storage(130, read_only, visibility(fragment))]
    pub params: Handle<ShaderBuffer>,
    #[texture(131, visibility(fragment))]
    #[sampler(132, visibility(fragment))]
    pub control0: Handle<Image>,
    #[texture(133, visibility(fragment))]
    pub control1: Handle<Image>,
    #[texture(134, visibility(fragment))]
    pub biome: Handle<Image>,
    #[texture(135, dimension = "2d_array", visibility(fragment))]
    #[sampler(136, visibility(fragment))]
    pub albedo: Handle<Image>,
    #[texture(137, dimension = "2d_array", visibility(fragment))]
    pub normal: Handle<Image>,
    /// The map's normal texture (`Terrain_Normal`), sampled with the control maps' sampler.
    #[texture(138, visibility(fragment))]
    pub map_normal: Handle<Image>,
}

impl MaterialExtension for TerrainSplat {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    // The RRP path's G-buffer write (src/rrp/).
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
        crate::rrp::caster::specialize(descriptor, layout, key.mesh_key)
    }
}

pub fn terrain_uniform(look: &TerrainLook, slices: u32, map_size: f32) -> TerrainUniform {
    let mut u = TerrainUniform {
        layer: [Vec4::ZERO; 8],
        uvmix: [Vec4::ZERO; 8],
        f0: [Vec4::ZERO; 8],
        tint: [Vec4::ZERO; 40],
        overlay: [Vec4::ZERO; 40],
        overlay_params: [Vec4::ZERO; 40],
        misc: Vec4::new(
            (slices >= 8) as u32 as f32,
            slices as f32,
            map_size * 0.5,
            look.fallback_metallic,
        ),
        fallback: Vec4::from((
            bevy::math::Vec3::from_array(look.fallback.0),
            look.fallback.1,
        )),
    };
    for (i, (s, l)) in look.splats.iter().zip(&look.layers).enumerate() {
        u.layer[i] = Vec4::new(1.0 / s.tiling.max(0.01), l.factor, l.falloff, l.smoothness);
        let [mult, start, dist] = s.uvmix;
        u.uvmix[i] = Vec4::new(mult, start, 1.0 / dist.max(1e-3), l.metallic);
        u.f0[i] = Vec4::new(l.specular * 0.08, 0.0, 0.0, 0.0);
        for (b, o) in s.biomes.iter().enumerate() {
            let [r, g, bl] = o.color;
            u.tint[i * 5 + b] = Vec4::new(r, g, bl, 1.0);
            u.overlay[i * 5 + b] = Vec4::from_array(o.overlay);
            u.overlay_params[i * 5 + b] = Vec4::from_array(o.overlay_params);
        }
    }
    u
}

/// What the terrain material needs beyond the shared binding.
#[derive(Resource)]
pub struct TerrainImages {
    pub alpha: Option<Handle<Image>>,
    /// World size in metres.
    pub size: f32,
}

/// Puts the map's layer images into the binding's handles.
pub fn insert_layer_images(
    images: &mut Assets<Image>,
    binding: &TerrainBinding,
    l: LayerImages,
    size: f32,
) -> TerrainImages {
    for (handle, image) in [
        (&binding.control0, l.control0),
        (&binding.control1, l.control1),
        (&binding.biome, l.biome),
        (&binding.normal, l.normal),
    ] {
        // Fixed handles never fail to insert.
        let _ = images.insert(handle, image);
    }
    TerrainImages {
        alpha: l.alpha.map(|a| images.add(a)),
        size,
    }
}

pub fn terrain_material(maps: &TerrainImages, binding: &TerrainBinding) -> TerrainMaterial {
    ExtendedMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: maps.alpha.clone(),
            alpha_mode: if maps.alpha.is_some() {
                AlphaMode::Mask(0.5)
            } else {
                AlphaMode::Opaque
            },
            perceptual_roughness: 0.9,
            // f0 = SpecularReflectivity (0.5) * 0.08 = Bevy's reflectance 0.5 (forward path).
            reflectance: 0.5,
            ..Default::default()
        },
        extension: TerrainSplat {
            params: binding.params.clone(),
            control0: binding.control0.clone(),
            control1: binding.control1.clone(),
            biome: binding.biome.clone(),
            albedo: binding.albedo.clone(),
            normal: binding.normal_array.clone(),
            map_normal: binding.normal.clone(),
        },
    }
}
