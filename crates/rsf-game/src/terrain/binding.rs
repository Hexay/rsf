//! The terrain's shader data under fixed handles, bound by the terrain material and by every
//! RustSurface material (Terrain Blend meshes sample the terrain under them:
//! `rust_terrain_splat.wesl`, bindings 130..138). Handles exist from app build with
//! placeholders (half map size 0 = no terrain); the terrain plugin fills the map textures in
//! place at Startup and swaps in new arrays/params handles when the arrays load
//! ([`rebind_rust_materials`]; materials arriving later bind the current handles on receipt).

use super::arrays::placeholder_array;
use super::material::TerrainUniform;
use crate::material::gpu::{RustMaterial, RustSurface};
use bevy::asset::{AssetId, Assets, Handle, RenderAssetUsages};
use bevy::image::Image;
use bevy::log::error;
use bevy::math::Vec4;
use bevy::prelude::Resource;
use bevy::render::render_resource::encase;
use bevy::render::storage::ShaderBuffer;

#[derive(Resource, Clone)]
pub struct TerrainBinding {
    pub params: Handle<ShaderBuffer>,
    pub control0: Handle<Image>,
    pub control1: Handle<Image>,
    pub biome: Handle<Image>,
    pub albedo: Handle<Image>,
    pub normal_array: Handle<Image>,
    /// The map's normal texture (`Terrain_Normal`).
    pub normal: Handle<Image>,
}

impl TerrainBinding {
    pub fn with_placeholders(images: &mut Assets<Image>, buffers: &mut Assets<ShaderBuffer>) -> Self {
        let mut flat = || images.add(crate::texture::white_image());
        let (control0, control1, biome, normal) = (flat(), flat(), flat(), flat());
        Self {
            params: buffers.add(storage(&empty_uniform())),
            control0,
            control1,
            biome,
            normal,
            albedo: images.add(placeholder_array()),
            normal_array: images.add(placeholder_array()),
        }
    }

    /// Before any material is prepared (Startup) only: later, a material can be prepared
    /// against the old GPU buffer; use [`Self::replace`].
    pub fn set_params(&self, buffers: &mut Assets<ShaderBuffer>, u: TerrainUniform) {
        // Fixed handles never fail to insert.
        let _ = buffers.insert(&self.params, storage(&u));
    }

    /// New handles for the arrays and params. Gotcha: replacing assets under the same handles
    /// left materials bound to the placeholders (prepared before the new GPU images); new handles
    /// make their bind groups wait for the upload.
    pub fn replace(
        &mut self,
        images: &mut Assets<Image>,
        buffers: &mut Assets<ShaderBuffer>,
        (albedo, normal): (Image, Image),
        u: TerrainUniform,
    ) {
        self.albedo = images.add(albedo);
        self.normal_array = images.add(normal);
        self.params = buffers.add(storage(&u));
    }

    pub fn bind(&self, e: &mut RustSurface) {
        e.terrain = self.params.clone();
        e.terrain_control0 = self.control0.clone();
        e.terrain_control1 = self.control1.clone();
        e.terrain_biome = self.biome.clone();
        e.terrain_albedo = self.albedo.clone();
        e.terrain_normal_array = self.normal_array.clone();
        e.terrain_normal = self.normal.clone();
    }
}

fn storage(u: &TerrainUniform) -> ShaderBuffer {
    let mut bytes = encase::StorageBuffer::new(Vec::<u8>::new());
    if let Err(e) = bytes.write(u) {
        error!("terrain params: {e}");
    }
    ShaderBuffer::new(bytes.into_inner(), RenderAssetUsages::RENDER_WORLD)
}

fn empty_uniform() -> TerrainUniform {
    TerrainUniform {
        layer: [Vec4::ZERO; 8],
        uvmix: [Vec4::ZERO; 8],
        f0: [Vec4::ZERO; 8],
        tint: [Vec4::ZERO; 40],
        overlay: [Vec4::ZERO; 40],
        overlay_params: [Vec4::ZERO; 40],
        fallback: Vec4::ZERO,
        misc: Vec4::ZERO,
    }
}

/// Points every material that melds the terrain at the binding's current handles.
pub fn rebind_rust_materials(materials: &mut Assets<RustMaterial>, binding: &TerrainBinding) {
    let ids: Vec<AssetId<RustMaterial>> = materials
        .iter()
        .filter(|(_, m)| m.extension.melds_terrain())
        .map(|(id, _)| id)
        .collect();
    for id in ids {
        if let Some(mut m) = materials.get_mut(id) {
            binding.bind(&mut m.extension);
        }
    }
}
