//! Per-frame wave textures from the baked field: a two-layer `Rgba16Float` array of displacement
//! (xyz, Unity axes) + Jacobian, and one of slopes (dDy/dx, dDy/dz, dDx/dx, dDz/dz). Texel
//! (col x, row z) = data index `x * 256 + z`. Layer 0 is octave 0 as baked; layer 1 stands in
//! for vanilla's runtime-FFT octave 1: the same field shrunk to `octaveScales[1]`, its time
//! sped up by the deep-water dispersion ratio sqrt(s0/s1) (displacement scales with size, slopes
//! do not). The real octave-1 spectrum is a deferred port.

use super::sim::{OceanSim, SIZE};
use half::f16;
use rayon::prelude::*;

const TEXELS: usize = SIZE * SIZE;
/// Bytes per layer of one texture (4 x f16 per texel).
pub const LAYER_BYTES: usize = TEXELS * 8;

/// The blended field scratch; the textures are written in place (`update`).
pub struct WaveLayers {
    field: Vec<[f32; 3]>,
}

impl Default for WaveLayers {
    fn default() -> Self {
        Self {
            field: vec![[0.0; 3]; TEXELS],
        }
    }
}

/// (time multiplier, displacement scale) of each layer for octave scales `s0`, `s1`.
pub fn layer_scales(s0: f32, s1: f32) -> [(f32, f32); 2] {
    [(1.0, 1.0), ((s0 / s1).sqrt(), s1 / s0)]
}

/// Where `update` writes: both arrays' bytes, layer-major (`LAYER_BYTES * 2` each).
pub struct WaveTargets<'a> {
    pub displacement: &'a mut [u8],
    pub slopes: &'a mut [u8],
}

impl WaveLayers {
    pub fn update(&mut self, sim: &OceanSim, time: f32, beaufort: f32, octaves: [f32; 2], out: WaveTargets<'_>) {
        let spacing = sim.tile() / SIZE as f32;
        for (layer, (speed, scale)) in layer_scales(octaves[0], octaves[1]).into_iter().enumerate() {
            sim.field(time * speed, beaufort, &mut self.field);
            let range = layer * LAYER_BYTES..(layer + 1) * LAYER_BYTES;
            write_layer(
                &self.field,
                spacing,
                scale,
                &mut out.displacement[range.clone()],
                &mut out.slopes[range],
            );
        }
    }
}

fn put(out: &mut [u8], v: [f32; 4]) {
    for (c, x) in out.as_chunks_mut::<2>().0.iter_mut().zip(v) {
        *c = f16::from_f32(x).to_le_bytes();
    }
}

/// One layer's texels; derivatives are periodic central differences over `spacing` metres.
fn write_layer(field: &[[f32; 3]], spacing: f32, scale: f32, disp: &mut [u8], slopes: &mut [u8]) {
    let at = |x: usize, z: usize| field[(x % SIZE) * SIZE + z % SIZE];
    let inv = 0.5 / spacing;
    disp.par_chunks_exact_mut(SIZE * 8)
        .zip(slopes.par_chunks_exact_mut(SIZE * 8))
        .enumerate()
        .for_each(|(z, (drow, srow))| {
            for x in 0..SIZE {
                let (l, r) = (at(x + SIZE - 1, z), at(x + 1, z));
                let (d, u) = (at(x, z + SIZE - 1), at(x, z + 1));
                let dx = [0, 1, 2].map(|c| (r[c] - l[c]) * inv);
                let dz = [0, 1, 2].map(|c| (u[c] - d[c]) * inv);
                let jacobian = (1.0 + dx[0]) * (1.0 + dz[2]) - dz[0] * dx[2];
                let p = at(x, z);
                put(&mut drow[x * 8..x * 8 + 8], [p[0] * scale, p[1] * scale, p[2] * scale, jacobian]);
                put(&mut srow[x * 8..x * 8 + 8], [dx[1], dz[1], dx[0], dz[2]]);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texel(bytes: &[u8], i: usize) -> [f32; 4] {
        std::array::from_fn(|c| {
            let o = i * 8 + c * 2;
            f16::from_le_bytes([bytes[o], bytes[o + 1]]).to_f32()
        })
    }

    #[test]
    fn layers_follow_dispersion_and_size() {
        let [l0, l1] = layer_scales(780.0, 73.0);
        assert_eq!(l0, (1.0, 1.0));
        assert!((l1.0 - 3.2688).abs() < 1e-3 && (l1.1 - 0.09359).abs() < 1e-4);
    }

    #[test]
    fn a_ramp_in_y_along_x_has_a_constant_slope_and_texels_are_row_major_in_z() {
        // y = 0.01 * x (metres per texel spacing 2), wrapped edges aside.
        let field: Vec<[f32; 3]> = (0..TEXELS)
            .map(|i| [0.0, (i / SIZE) as f32 * 0.02, 0.0])
            .collect();
        let (mut d, mut s) = (vec![0; LAYER_BYTES], vec![0; LAYER_BYTES]);
        write_layer(&field, 2.0, 1.0, &mut d, &mut s);
        let (x, z) = (10, 3);
        let slope = texel(&s, z * SIZE + x);
        assert!((slope[0] - 0.01).abs() < 1e-4 && slope[1].abs() < 1e-6);
        assert!((texel(&d, z * SIZE + x)[1] - 0.2).abs() < 1e-3);
        assert!((texel(&d, z * SIZE + x)[3] - 1.0).abs() < 1e-3, "flat Jacobian is 1");
    }

    /// Main-thread cost of one wave update (`-- --ignored --nocapture wave_update_cost`).
    #[test]
    #[ignore]
    fn wave_update_cost() {
        let frames = super::super::sim::FRAMES;
        let bytes = vec![1u8; frames * TEXELS * 6];
        let Some(sim) = OceanSim::from_bytes(&bytes, vec![0.0], 780.0) else { panic!("size") };
        let (mut layers, mut d, mut s) = (WaveLayers::default(), vec![0; LAYER_BYTES * 2], vec![0; LAYER_BYTES * 2]);
        let n = 50;
        let t0 = std::time::Instant::now();
        for i in 0..n {
            let out = WaveTargets {
                displacement: &mut d,
                slopes: &mut s,
            };
            layers.update(&sim, i as f32 * 0.016, 1.0, [780.0, 73.0], out);
        }
        println!("wave update: {:.3} ms", t0.elapsed().as_secs_f64() * 1000.0 / n as f64);
    }
}
