//! The types `ext.rs` fills, without Bevy: the uniform mirrors rsf-game's `RustSurfaceUniform`
//! (and the WGSL `RustSurface` struct) field for field; images are texture indices.

use bevy::math::Vec4;

pub type Img = Option<usize>;

#[derive(Clone, Debug, Default)]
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
    pub terrain_layer: Vec4,
    pub terrain_dir: Vec4,
    pub terrain_mask_st: Vec4,
    pub detail_blend_flags: u32,
    pub flags2: u32,
    pub detail2_blend_flags: u32,
}

impl RustSurfaceUniform {
    /// WGSL uniform bytes: four u32 and four f32, the vec4s in declaration order, three trailing
    /// u32 and the struct's padding to 16.
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(512);
        for u in [
            self.flags,
            self.layer_count,
            self.vertex_color_mode,
            self.vertex_alpha_mode,
        ] {
            out.extend_from_slice(&u.to_le_bytes());
        }
        for f in [
            self.metallic,
            self.smoothness,
            self.normal_scale,
            self.occlusion_strength,
        ] {
            out.extend_from_slice(&f.to_le_bytes());
        }
        let singles = [
            self.spec_color,
            self.misc,
            self.emission,
            self.emission_st,
            self.emission_mask_st,
            self.detail_color,
            self.detail_st,
            self.detail_params,
            self.detail_weight,
            self.detail_mask_st,
        ];
        let arrays = [
            self.layer_color,
            self.layer_st,
            self.layer_height_st,
            self.layer_params,
            self.layer_params2,
            self.layer_params3,
        ];
        let tail = [
            self.translucency,
            self.detail2_color,
            self.detail2_st,
            self.detail2_params,
            self.terrain_layer,
            self.terrain_dir,
            self.terrain_mask_st,
        ];
        let vecs = singles.iter().chain(arrays.iter().flatten());
        for v in vecs.chain(tail.iter()) {
            for f in v.to_array() {
                out.extend_from_slice(&f.to_le_bytes());
            }
        }
        for u in [
            self.detail_blend_flags,
            self.flags2,
            self.detail2_blend_flags,
            0,
        ] {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct RustSurface {
    pub params: RustSurfaceUniform,
    pub normal_map: Img,
    pub mask_map: Img,
    pub occlusion_map: Img,
    pub detail_albedo: Img,
    pub detail_normal: Img,
    pub detail_mask: Img,
    pub translucency_map: Img,
    pub detail_occlusion: Img,
    pub layer_albedo_0: Img,
    pub layer_albedo_1: Img,
    pub layer_albedo_2: Img,
    pub layer_normal_0: Img,
    pub layer_normal_1: Img,
    pub layer_normal_2: Img,
    pub layer_mask_0: Img,
    pub layer_mask_1: Img,
    pub layer_mask_2: Img,
    pub layer_height_0: Img,
    pub layer_height_1: Img,
    pub layer_height_2: Img,
    pub emission_map: Img,
    pub emission_mask: Img,
    pub detail2_albedo: Img,
    pub detail2_normal: Img,
    pub detail2_mask: Img,
    pub terrain_mask: Img,
}

impl RustSurface {
    /// Images in WGSL binding order 101..=126.
    pub fn images(&self) -> [Img; 26] {
        [
            self.normal_map,
            self.mask_map,
            self.occlusion_map,
            self.detail_albedo,
            self.detail_normal,
            self.detail_mask,
            self.translucency_map,
            self.detail_occlusion,
            self.layer_albedo_0,
            self.layer_albedo_1,
            self.layer_albedo_2,
            self.layer_normal_0,
            self.layer_normal_1,
            self.layer_normal_2,
            self.layer_mask_0,
            self.layer_mask_1,
            self.layer_mask_2,
            self.layer_height_0,
            self.layer_height_1,
            self.layer_height_2,
            self.emission_map,
            self.emission_mask,
            self.detail2_albedo,
            self.detail2_normal,
            self.detail2_mask,
            self.terrain_mask,
        ]
    }
}
