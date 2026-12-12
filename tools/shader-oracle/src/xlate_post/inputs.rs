//! Synthetic inputs for the post chain: an HDR scene with highlights over the bloom threshold, a
//! graded frame with hard edges for FXAA, the small constant textures, and grading values from
//! rsf-game's own Hable curve.

use super::chain::{self, Bloom, Chain, Fxaa, SharpenVignette, Tex};
use super::hable::{Hable, HableInputs, Segment};
use crate::scene::{Image, ImageKind, Target};
use half::f16;
use rsf_assets::typed::TextureSettings;
use rsf_assets::upload::GpuFormat;
use std::collections::HashMap;

pub const LINEAR_CLAMP: TextureSettings = TextureSettings {
    filter_mode: 1,
    aniso: 1,
    mip_bias: 0.0,
    wrap_u: 1,
    wrap_v: 1,
    wrap_w: 1,
};

const DIRT_SIZE: (u32, u32) = (64, 32);

fn hash(x: u32, y: u32, c: u32) -> f32 {
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ c.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h >> 8) as f32 / 16_777_216.0
}

/// A half-float image: what both sides upload, so they sample identical bits.
pub fn half_image(name: &str, w: u32, h: u32, px: impl Fn(u32, u32) -> [f32; 4]) -> Image {
    let mut data = Vec::with_capacity((w * h * 8) as usize);
    for y in 0..h {
        for x in 0..w {
            data.extend(px(x, y).iter().flat_map(|v| f16::from_f32(*v).to_le_bytes()));
        }
    }
    Image {
        name: name.into(),
        kind: ImageKind::D2,
        width: w,
        height: h,
        layers: 1,
        mips: 1,
        format: GpuFormat::Rgba16f,
        srgb: false,
        data,
        settings: Some(LINEAR_CLAMP),
    }
}

pub fn from_target(name: &str, t: &Target) -> Image {
    half_image(name, t.width, t.height, |x, y| t.pixels[(y * t.width + x) as usize])
}

fn scene(w: u32, h: u32) -> Image {
    half_image("scene", w, h, |x, y| {
        let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
        let mut c = [0.02 + 1.4 * u, 0.05 + 0.9 * v, 0.6 - 0.5 * u * v];
        for (i, ch) in c.iter_mut().enumerate() {
            *ch += 0.2 * hash(x, y, i as u32);
        }
        // Highlights: discs from just over the bloom knee to far past the clamp.
        for (k, peak) in [3.0f32, 9.0, 40.0, 900.0].into_iter().enumerate() {
            let (cx, cy) = (0.2 + 0.2 * k as f32, 0.3 + 0.13 * k as f32);
            let d = ((u - cx) * (u - cx) * 3.0 + (v - cy) * (v - cy)).sqrt();
            if d < 0.035 {
                c = [peak, peak * 0.8, peak * (0.4 + 0.15 * k as f32)];
            }
        }
        [c[0], c[1], c[2], 1.0]
    })
}

fn graded(w: u32, h: u32) -> Image {
    half_image("graded", w, h, |x, y| {
        let bar = (x as f32 * 0.37 + y as f32 * 0.21).sin() > 0.0;
        let ring = ((x as f32 - w as f32 * 0.5).hypot(y as f32 - h as f32 * 0.5) * 0.12).sin() > 0.3;
        let base = if bar != ring { 0.8 } else { 0.15 };
        [
            base + 0.05 * hash(x, y, 7),
            base * 0.9 + 0.05 * hash(x, y, 8),
            base * (0.5 + 0.5 * x as f32 / w as f32) + 0.05 * hash(x, y, 9),
            1.0,
        ]
    })
}

/// Every [`Tex`] the chain reads but no step writes.
pub fn images(screen: (u32, u32)) -> HashMap<Tex, Image> {
    let solid = |name: &str, v: [f32; 4]| half_image(name, 1, 1, |_, _| v);
    HashMap::from([
        (Tex::Scene, scene(screen.0, screen.1)),
        (Tex::Graded, graded(screen.0, screen.1)),
        (Tex::Exposure, solid("exposure", [0.75, 0.75, 0.75, 1.0])),
        (Tex::Curves, solid("curves", [0.5; 4])),
        (
            Tex::SpectralLut,
            half_image("spectral", 3, 1, |x, _| [f32::from(x == 0), f32::from(x == 1), f32::from(x == 2), 1.0]),
        ),
        (Tex::White, solid("white", [1.0; 4])),
        (
            Tex::Dirt,
            half_image("dirt", DIRT_SIZE.0, DIRT_SIZE.1, |x, y| [hash(x, y, 1), hash(x, y, 2), hash(x, y, 3), 1.0]),
        ),
    ])
}

fn segment(s: &Segment) -> [[f32; 4]; 2] {
    [[s.offset[0], s.offset[1], s.scale[0], s.scale[1]], [s.ln_a, s.b, 0.0, 0.0]]
}

/// A non-neutral grade in `lighting::post::RustPost`'s field order, on the pipeline's default
/// Hable curve.
fn grading() -> [[f32; 4]; 12] {
    let c = Hable::new(HableInputs {
        toe_strength: 0.01,
        toe_length: 0.2,
        shoulder_strength: 0.4,
        shoulder_length: 2.0,
        shoulder_angle: 1.0,
        gamma: 1.0,
    });
    let (toe, mid, sho) = (segment(&c.toe), segment(&c.mid), segment(&c.shoulder));
    [
        [0.75, 1.3, 1.12, 0.9],
        [1.03, 0.99, 0.95, 0.0],
        [0.01, -0.005, 0.0, 0.0],
        [0.95, 1.0, 1.05, 0.0],
        [1.05, 1.0, 0.97, 0.0],
        [c.inv_w, c.x0, c.x1, 0.0],
        toe[0],
        toe[1],
        mid[0],
        mid[1],
        sho[0],
        sho[1],
    ]
}

/// The variants [`chain`] does not reach: full-quality bloom, the other FXAA qualities,
/// sharpen alone.
pub fn other_variants() -> [Chain; 2] {
    let full = chain();
    [
        Chain {
            bloom: full.bloom.map(|b| Bloom { fast_mode: false, ..b }),
            fxaa: Some(Fxaa { quality: 0, ..Fxaa::default() }),
            sharpen_vignette: full.sharpen_vignette.map(|s| SharpenVignette { vignette: false, ..s }),
            grading: full.grading,
        },
        Chain {
            fxaa: Some(Fxaa { quality: 1, ..Fxaa::default() }),
            ..Chain::default()
        },
    ]
}

/// Everything on, with main_base_RRP's bloom overrides and a visible vignette off centre (so a
/// row-order mistake shows).
pub fn chain() -> Chain {
    Chain {
        bloom: Some(Bloom {
            intensity: 0.15,
            threshold: 1.5,
            clamp: 15.0,
            diffusion: 6.0,
            anamorphic_ratio: 0.2,
            fast_mode: true,
            dirt_intensity: 5.0,
            dirt_size: Some(DIRT_SIZE),
            ..Bloom::default()
        }),
        fxaa: Some(Fxaa::default()),
        sharpen_vignette: Some(SharpenVignette {
            sharpen: true,
            strength: 3.0,
            clamp: 0.2,
            vignette: true,
            center: [0.4, 0.3],
            intensity: 0.3,
            smoothness: 0.5,
            roundness: 0.8,
            ..SharpenVignette::default()
        }),
        grading: chain::grading(&grading()),
    }
}
