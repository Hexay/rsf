//! BRP_Bloom: the pyramid's sizes and constants, its draws, and what the uber pass reads of it.

use super::{BLOOM, PassRef, Step, Tex, Value, gamma_to_linear, texel_size};

/// `BRP_BloomPass.MAX_BLOOM_PYRAMID_LEVELS`.
const MAX_LEVELS: i32 = 16;

/// The `BRP_Bloom` volume component.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bloom {
    pub intensity: f32,
    pub threshold: f32,
    pub soft_knee: f32,
    pub clamp: f32,
    pub diffusion: f32,
    pub anamorphic_ratio: f32,
    /// As serialized (gamma).
    pub color: [f32; 3],
    pub fast_mode: bool,
    pub dirt_intensity: f32,
    /// The dirt texture's size; None = Unity's black texture.
    pub dirt_size: Option<(u32, u32)>,
}

impl Default for Bloom {
    /// The component's parameter initialisers.
    fn default() -> Self {
        Self {
            intensity: 0.0,
            threshold: 1.0,
            soft_knee: 0.5,
            clamp: 65472.0,
            diffusion: 7.0,
            anamorphic_ratio: 0.0,
            color: [1.0; 3],
            fast_mode: false,
            dirt_intensity: 0.0,
            dirt_size: None,
        }
    }
}

/// The pyramid `BRP_BloomPass.Record` sets up.
#[derive(Clone, Debug, PartialEq)]
pub struct BloomPlan {
    /// Level sizes, largest first; the result has the first one's.
    pub sizes: Vec<(u32, u32)>,
    pub sample_scale: f32,
    pub threshold: [f32; 4],
    pub clamp: f32,
}

impl Bloom {
    /// port: BRP_Bloom.IsActive
    pub fn is_active(&self) -> bool {
        self.intensity > 0.0
    }

    /// port: BRP_BloomPass.Record
    pub fn plan(&self, (width, height): (u32, u32)) -> BloomPlan {
        let ratio = self.anamorphic_ratio.clamp(-1.0, 1.0);
        let rw = if ratio < 0.0 { -ratio } else { 0.0 };
        let rh = if ratio > 0.0 { ratio } else { 0.0 };
        let mut w = (width as f32 / (2.0 - rw)).floor() as i32; // as-ok: render target size
        let mut h = (height as f32 / (2.0 - rh)).floor() as i32; // as-ok: render target size
        // TODO(exact): Mathf.Log(x, 2) is a double log quotient narrowed to float.
        let log = (f64::from(w.max(h)).ln() / 2f64.ln()) as f32 + self.diffusion.min(10.0) - 10.0;
        let whole = log.floor() as i32; // as-ok: iteration count
        let iterations = whole.clamp(1, MAX_LEVELS);
        let threshold = gamma_to_linear(self.threshold);
        let knee = threshold * self.soft_knee + 1e-5;
        let mut sizes = Vec::new();
        for _ in 0..iterations {
            sizes.push((w.max(1) as u32, h.max(1) as u32));
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }
        BloomPlan {
            sizes,
            sample_scale: 0.5 + log - whole as f32,
            threshold: [threshold, threshold - knee, knee * 2.0, 0.25 / knee],
            clamp: gamma_to_linear(self.clamp),
        }
    }

    /// port: BRP_BloomPass.Render (the pyramid draws)
    pub(super) fn steps(&self, plan: &BloomPlan, screen: (u32, u32), out: &mut Vec<Step>) {
        let quality = usize::from(self.fast_mode);
        let n = plan.sizes.len();
        let shared: [Value; 3] = [
            ("_Threshold", plan.threshold),
            ("_Params", [plan.clamp, 0.0, 0.0, 0.0]),
            ("_SampleScale", [plan.sample_scale, 0.0, 0.0, 0.0]),
        ];
        let mut step = |label, pass: usize, from: (Tex, (u32, u32)), bloom: Option<Tex>, to: (Tex, (u32, u32))| {
            let mut globals = shared.to_vec();
            globals.push(("_PostFXSource_TexelSize", texel_size(from.1)));
            let mut inputs = vec![("_PostFXSource", from.0), ("_AutoExposureTex", Tex::Exposure)];
            inputs.extend(bloom.map(|b| ("_BloomTex", b)));
            out.push(Step {
                label,
                shader: BLOOM,
                pass: PassRef::Index(pass),
                keywords: Vec::new(),
                globals,
                inputs,
                output: to.0,
                size: to.1,
            });
        };
        let mut last = (Tex::Scene, screen);
        for (i, &size) in plan.sizes.iter().enumerate() {
            let to = if n == 1 { Tex::Bloom } else { Tex::BloomDown(i as u8) };
            let (label, pass) = if i == 0 { ("bloom prefilter", quality) } else { ("bloom downsample", 2 + quality) };
            step(label, pass, last, None, (to, size));
            last = (to, size);
        }
        for i in (0..n.saturating_sub(1)).rev() {
            let to = if i == 0 { Tex::Bloom } else { Tex::BloomUp(i as u8) };
            step("bloom upsample", 4 + quality, last, Some(Tex::BloomDown(i as u8)), (to, plan.sizes[i]));
            last = (to, plan.sizes[i]);
        }
    }

    /// port: BRP_BloomPass.Render (the globals the uber pass reads)
    pub(super) fn uber_globals(&self, plan: &BloomPlan, (sw, sh): (u32, u32)) -> [Value; 4] {
        // port: RustRenderPipelineUtils.Exp2
        let strength = (self.intensity / 10.0 * std::f32::consts::LN_2).exp() - 1.0;
        // Unity's black texture is 4x4.
        let (dw, dh) = self.dirt_size.unwrap_or((4, 4));
        let (dirt, screen) = (dw as f32 / dh as f32, sw as f32 / sh as f32);
        let mut tile = [1.0, 1.0, 0.0, 0.0];
        if dirt > screen {
            tile[0] = screen / dirt;
            tile[2] = (1.0 - tile[0]) * 0.5;
        } else if screen > dirt {
            tile[1] = dirt / screen;
            tile[3] = (1.0 - tile[1]) * 0.5;
        }
        let c = self.color.map(gamma_to_linear);
        // See `ROWS_TOP_DOWN`: the dirt texture keeps Unity's bottom-up rows, so its V flips.
        let tile = [tile[0], -tile[1], tile[2], tile[1] + tile[3]];
        [
            ("_Bloom_DirtTileOffset", tile),
            ("_Bloom_Settings", [plan.sample_scale, strength, self.dirt_intensity, plan.sizes.len() as f32]),
            ("_Bloom_Color", [c[0], c[1], c[2], 1.0]),
            ("_BloomTex_TexelSize", texel_size(plan.sizes[0])),
        ]
    }
}

/// main_base_RRP's BRP_Bloom overrides.
#[cfg(test)]
pub(super) fn vanilla() -> Bloom {
    Bloom {
        intensity: 0.15,
        threshold: 1.5,
        clamp: 15.0,
        diffusion: 6.0,
        anamorphic_ratio: 0.2,
        fast_mode: true,
        dirt_intensity: 5.0,
        dirt_size: Some((2048, 1024)),
        ..Bloom::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pyramid_follows_record() {
        let plan = vanilla().plan((1920, 1080));
        // 960 x floor(1080 / 1.8); log2(960) + 6 - 10 = 5.9 -> 5 levels.
        assert_eq!(plan.sizes, vec![(960, 600), (480, 300), (240, 150), (120, 75), (60, 37)]);
        assert!((plan.sample_scale - 1.4069).abs() < 1e-3, "{}", plan.sample_scale);
        let t = 1.5f32.powf(2.2);
        assert!((plan.threshold[0] - t).abs() < 1e-6 && (plan.threshold[2] - (t + 2e-5)).abs() < 1e-5);
        assert!((plan.clamp - 15f32.powf(2.2)).abs() < 1e-3);
    }

    #[test]
    fn dirt_keeps_its_aspect() {
        let b = vanilla();
        let plan = b.plan((1920, 1080));
        let tile = b.uber_globals(&plan, (1920, 1080))[0].1;
        // Dirt 2:1 on a 16:9 screen: narrower in x, centred; V flipped.
        assert!((tile[0] - (16.0 / 9.0) / 2.0).abs() < 1e-6 && (tile[2] - (1.0 - tile[0]) * 0.5).abs() < 1e-6);
        assert_eq!((tile[1], tile[3]), (-1.0, 1.0));
    }
}
