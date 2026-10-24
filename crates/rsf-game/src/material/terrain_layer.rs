//! Terrain Blend's terrain layer (`_TERRAINLAYER_ON`): the terrain's own surface at the
//! fragment's world position replaces the mesh's by
//! w = min(|k * source * (factor + 1)| ^ falloff, 1), k = saturate(N . direction) with
//! `_TerrainLayer_BlendDetail` on, else the terrain's composite splat height
//! (`rust_surface.wesl` `terrain_meld`).

/// What scales the weight, per the variant's keyword.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainSource {
    /// `_TERRAINLAYER_BLEND_VERTEXALPHA`
    VertexAlpha,
    /// `_TERRAINLAYER_BLEND_VERTEXCOLOR` (red)
    VertexRed,
    /// `_TERRAINLAYER_BLEND_MASK`: `_TerrainLayer_BlendMask` red.
    Mask,
    /// No blend keyword: a height-above-terrain blend. TODO: not ported, draws no meld.
    Height,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainLayer {
    pub source: TerrainSource,
    pub factor: f32,
    pub falloff: f32,
    /// `_TerrainLayer_BlendDetail` on: k from the mesh normal and `direction` (Unity world).
    pub by_direction: bool,
    pub direction: [f32; 3],
    pub mask: Option<usize>,
    pub mask_st: [f32; 4],
    pub mask_uv1: bool,
    pub mask_invert: bool,
}
