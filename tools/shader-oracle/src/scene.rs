//! The fixed inputs both sides render: a unit quad on the Unity world XZ plane seen from above
//! by an orthographic camera, so every pixel carries a distinct, exactly interpolated
//! (uv0, uv1, vertex colour) with a constant normal and tangent. Pixel (i, j) of a W x H target
//! sits at world x = (i + 0.5) / W, z = 1 - (j + 0.5) / H.

use bytemuck::{Pod, Zeroable};
use rsf_assets::typed::TextureSettings;
use rsf_assets::upload::GpuFormat;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    /// TEXCOORD0..3.
    pub uv: [[f32; 4]; 4],
    pub color: [f32; 4],
}

impl Vertex {
    pub const STRIDE: u32 = 120;
    pub const POS: u32 = 0;
    pub const NORMAL: u32 = 12;
    pub const TANGENT: u32 = 24;
    pub const UV: u32 = 40;
    pub const COLOR: u32 = 104;
}

/// Unity world-space camera position (above the quad's centre).
pub const CAMERA: [f32; 3] = [0.5, 10.0, 0.5];

/// The quad's four corners: uv0..uv3 = (x, z), colour = (x, z, 1 - x, 1 - z).
pub fn quad() -> (Vec<Vertex>, Vec<u32>) {
    let v = |x: f32, z: f32| Vertex {
        pos: [x, 0.0, z],
        normal: [0.0, 1.0, 0.0],
        tangent: [1.0, 0.0, 0.0, 1.0],
        uv: [[x, z, 0.0, 0.0]; 4],
        color: [x, z, 1.0 - x, 1.0 - z],
    };
    (
        vec![v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0), v(0.0, 1.0)],
        vec![0, 2, 1, 0, 3, 2],
    )
}

/// Row-major 4x4 (`m[row][col]`): Unity world -> D3D clip, x -> [-1, 1], z -> [-1, 1] (up on
/// screen), depth 0.5.
pub fn view_proj() -> [[f32; 4]; 4] {
    [
        [2.0, 0.0, 0.0, -1.0],
        [0.0, 0.0, 2.0, -1.0],
        [0.0, 0.0, 0.0, 0.5],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Row-major world -> view (Unity: right-handed view space, camera looks down its -z).
pub fn view() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, -CAMERA[0]],
        [0.0, 0.0, 1.0, -CAMERA[2]],
        [0.0, 1.0, 0.0, -CAMERA[1]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

pub const IDENTITY: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    D2,
    Cube,
    Array,
    /// 3D, `layers` slices, top mip only.
    Volume,
}

/// One texture's mip chain (`mips` levels, 1 = top only) for every layer (layer-major), as both
/// sides upload it.
#[derive(Debug, Clone)]
pub struct Image {
    pub name: String,
    pub kind: ImageKind,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub mips: u32,
    pub format: GpuFormat,
    pub srgb: bool,
    pub data: Vec<u8>,
    /// The texture's own sampler settings (scene renders); None = the oracle's point sampler.
    pub settings: Option<TextureSettings>,
}

impl Image {
    pub fn solid(name: &str, rgba: [u8; 4], srgb: bool) -> Self {
        Self {
            name: name.into(),
            kind: ImageKind::D2,
            width: 1,
            height: 1,
            layers: 1,
            mips: 1,
            format: GpuFormat::Rgba8,
            srgb,
            data: rgba.to_vec(),
            settings: None,
        }
    }

    /// `(width, height, row pitch, rows)` of mip `m`.
    pub fn level(&self, m: u32) -> (u32, u32, u32, u32) {
        let (w, h) = ((self.width >> m).max(1), (self.height >> m).max(1));
        match self.format.block_bytes() {
            Some(b) => (w, h, w.div_ceil(4) * b as u32, h.div_ceil(4)),
            None => (w, h, w * self.format.texel_bytes() as u32, h),
        }
    }

    /// Bytes of one layer's whole chain.
    pub fn chain_bytes(&self) -> usize {
        (0..self.mips)
            .map(|m| {
                let (_, _, pitch, rows) = self.level(m);
                (pitch * rows) as usize
            })
            .sum()
    }

    /// Bytes of one row of blocks (block formats) or texels.
    pub fn row_pitch(&self) -> u32 {
        match self.format.block_bytes() {
            Some(b) => self.width.div_ceil(4) * b as u32,
            None => self.width * self.format.texel_bytes() as u32,
        }
    }

    pub fn rows(&self) -> u32 {
        match self.format.block_bytes() {
            Some(_) => self.height.div_ceil(4),
            None => self.height,
        }
    }

    pub fn layer_bytes(&self) -> usize {
        (self.row_pitch() * self.rows()) as usize
    }
}

/// A float RGBA render target read back.
#[derive(Debug, Clone)]
pub struct Target {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[f32; 4]>,
}
