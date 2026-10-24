//! The terrain material: `StandardMaterial` (lighting; its base texture is the alpha map, so
//! holes cut through the prepass and shadows too) extended by [`TerrainSplat`], whose fragment
//! shader (`assets/shaders/rust_terrain.wesl`) height-blends the eight splat layers of the
//! client's terrain texture arrays by the control maps, tinted and coated per biome. The
//! uniform layout must match the shader.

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
    /// Per layer and biome (`layer * 5 + biome`): linear tint.
    pub tint: [Vec4; 40],
    /// Per layer and biome: overlay linear rgb, a strength.
    pub overlay: [Vec4; 40],
    /// Per layer and biome: overlay smoothness, normal intensity, blend factor, falloff.
    pub overlay_params: [Vec4; 40],
    /// Fallback linear albedo, a smoothness.
    pub fallback: Vec4,
    /// x 1 when the arrays are bound (else flat tints), y slices in the arrays.
    pub misc: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct TerrainSplat {
    #[uniform(100)]
    pub params: TerrainUniform,
    #[texture(101)]
    #[sampler(102)]
    pub control0: Handle<Image>,
    #[texture(103)]
    pub control1: Handle<Image>,
    #[texture(104)]
    pub biome: Handle<Image>,
    #[texture(105, dimension = "2d_array")]
    #[sampler(106)]
    pub albedo: Handle<Image>,
    #[texture(107, dimension = "2d_array")]
    pub normal: Handle<Image>,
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

pub fn terrain_uniform(look: &TerrainLook, slices: u32) -> TerrainUniform {
    let mut u = TerrainUniform {
        layer: [Vec4::ZERO; 8],
        tint: [Vec4::ZERO; 40],
        overlay: [Vec4::ZERO; 40],
        overlay_params: [Vec4::ZERO; 40],
        misc: Vec4::new((slices >= 8) as u32 as f32, slices as f32, 0.0, 0.0),
        fallback: Vec4::from((
            bevy::math::Vec3::from_array(look.fallback.0),
            look.fallback.1,
        )),
    };
    for (i, (s, l)) in look.splats.iter().zip(&look.layers).enumerate() {
        u.layer[i] = Vec4::new(1.0 / s.tiling.max(0.01), l.factor, l.falloff, l.smoothness);
        for (b, o) in s.biomes.iter().enumerate() {
            let [r, g, bl] = o.color;
            u.tint[i * 5 + b] = Vec4::new(r, g, bl, 1.0);
            u.overlay[i * 5 + b] = Vec4::from_array(o.overlay);
            u.overlay_params[i * 5 + b] = Vec4::from_array(o.overlay_params);
        }
    }
    u
}

#[derive(Resource)]
pub struct TerrainImages {
    pub control0: Handle<Image>,
    pub control1: Handle<Image>,
    pub biome: Handle<Image>,
    pub alpha: Option<Handle<Image>>,
}

/// Adds the map's layer images to `images`.
pub fn add_layer_images(images: &mut Assets<Image>, l: LayerImages) -> TerrainImages {
    TerrainImages {
        control0: images.add(l.control0),
        control1: images.add(l.control1),
        biome: images.add(l.biome),
        alpha: l.alpha.map(|a| images.add(a)),
    }
}

/// The material; `albedo`/`normal` are the texture arrays (a placeholder until they load).
pub fn terrain_material(
    maps: &TerrainImages,
    look: &TerrainLook,
    albedo: Handle<Image>,
    normal: Handle<Image>,
    slices: u32,
) -> TerrainMaterial {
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
            // f0 = SpecularReflectivity (0.5) * 0.08 = Bevy's reflectance 0.5.
            reflectance: 0.5,
            ..Default::default()
        },
        extension: TerrainSplat {
            params: terrain_uniform(look, slices),
            control0: maps.control0.clone(),
            control1: maps.control1.clone(),
            biome: maps.biome.clone(),
            albedo,
            normal,
        },
    }
}
