//! The ocean's baked wave frames (`<OceanSettings>.physicsdata.dat` in the client's
//! StreamingAssets): per spectrum (one per Beaufort step), 72 frames at 4 Hz looping every 18 s,
//! of a 256x256 displacement field tiling every `octaveScales[0]` metres. Samples are `i16 x3`
//! scaled by 20/32766, indexed `x * 256 + z` (Unity axes). Vanilla blends two spectra by Beaufort
//! and two frames by time.
//! TODO: CPU water height for gameplay (vanilla inverts the horizontal displacement with four
//! lookups, then fades by shore distance and depth); nothing in rsf-game needs it yet.

pub const SIZE: usize = 256;
pub const FRAMES: usize = 72;
const FRAME_RATE: f32 = 4.0;
const LOOP_SECONDS: f32 = FRAMES as f32 / FRAME_RATE;
const SHORT_SCALE: f32 = 20.0 / 32766.0;
const TEXELS: usize = SIZE * SIZE;

pub struct OceanSim {
    data: Vec<i16>,
    /// Beaufort value of each spectrum, ascending.
    beauforts: Vec<f32>,
    /// Metres per tile of the baked field (`octaveScales[0]`).
    tile: f32,
}

/// (index a, index b, blend) of two neighbours.
pub type Pick = (usize, usize, f32);

impl OceanSim {
    /// `bytes` must hold exactly `beauforts.len()` spectra of frames.
    pub fn from_bytes(bytes: &[u8], beauforts: Vec<f32>, tile: f32) -> Option<Self> {
        let expect = beauforts.len() * FRAMES * TEXELS * 6;
        if bytes.len() != expect || beauforts.is_empty() || tile <= 0.0 {
            return None;
        }
        let data = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect();
        Some(Self {
            data,
            beauforts,
            tile,
        })
    }

    pub fn tile(&self) -> f32 {
        self.tile
    }

    /// Frames around `time` (seconds, looping).
    pub fn frames(time: f32) -> Pick {
        let t = time.rem_euclid(LOOP_SECONDS) * FRAME_RATE;
        let f0 = (t.floor() as usize).min(FRAMES - 1); // as-ok: render
        (f0, (f0 + 1) % FRAMES, t - f0 as f32)
    }

    pub fn spectra(&self, beaufort: f32) -> Pick {
        pick(&self.beauforts, beaufort)
    }

    fn sample(&self, spectrum: usize, frame: usize, i: usize) -> [f32; 3] {
        let o = ((spectrum * FRAMES + frame) * TEXELS + i) * 3;
        [0, 1, 2].map(|c| self.data[o + c] as f32 * SHORT_SCALE)
    }

    fn blended(&self, s: Pick, f: Pick, i: usize) -> [f32; 3] {
        let lerp = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t);
        let a = lerp(self.sample(s.0, f.0, i), self.sample(s.1, f.0, i), s.2);
        let b = lerp(self.sample(s.0, f.1, i), self.sample(s.1, f.1, i), s.2);
        lerp(a, b, f.2)
    }

    /// The whole blended field at `time`, in data order (`x * 256 + z`).
    pub fn field(&self, time: f32, beaufort: f32, out: &mut [[f32; 3]]) {
        use rayon::prelude::*;
        let (s, f) = (self.spectra(beaufort), Self::frames(time));
        out[..TEXELS]
            .par_chunks_mut(SIZE)
            .enumerate()
            .for_each(|(row, o)| {
                for (k, t) in o.iter_mut().enumerate() {
                    *t = self.blended(s, f, row * SIZE + k);
                }
            });
    }
}

/// The two spectra around `beaufort` (clamped to 0..10) and their blend; outside every range,
/// spectrum 0.
pub fn pick(beauforts: &[f32], beaufort: f32) -> Pick {
    let b = beaufort.clamp(0.0, 10.0);
    beauforts
        .windows(2)
        .enumerate()
        .find(|(_, w)| b >= w[0] && b <= w[1])
        .map_or((0, 0, 0.0), |(i, w)| {
            let span = w[1] - w[0];
            let t = if span > 0.0 { (b - w[0]) / span } else { 0.0 };
            (i, i + 1, t)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spectrum s, frame f: x displacement = s, y = frame index / 10, z = data index parity.
    fn synthetic(spectra: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(spectra * FRAMES * TEXELS * 6);
        for s in 0..spectra {
            for f in 0..FRAMES {
                for i in 0..TEXELS {
                    let v = [s as f32, f as f32 / 10.0, (i % 2) as f32];
                    for c in v {
                        out.extend(((c / SHORT_SCALE).round() as i16).to_le_bytes());
                    }
                }
            }
        }
        out
    }

    #[test]
    fn frames_loop_every_18_seconds() {
        assert_eq!(OceanSim::frames(0.0), (0, 1, 0.0));
        let (a, b, t) = OceanSim::frames(17.9);
        assert_eq!((a, b), (71, 0));
        assert!((t - 0.6).abs() < 1e-3);
        assert_eq!(OceanSim::frames(18.125).0, 0);
    }

    #[test]
    fn spectra_blend_by_beaufort_steps() {
        let sim = OceanSim::from_bytes(&synthetic(3), vec![0.0, 5.0, 10.0], 780.0);
        let Some(sim) = sim else { panic!("size") };
        assert_eq!(sim.spectra(1.0), (0, 1, 0.2));
        assert_eq!(sim.spectra(10.0).1, 2);
        assert_eq!(sim.spectra(-3.0), (0, 1, 0.0));
        let mut field = vec![[0.0; 3]; TEXELS];
        sim.field(0.125, 7.5, &mut field);
        assert!((field[0][0] - 1.5).abs() < 1e-3, "x blends spectra 1 and 2");
        assert!((field[0][1] - 0.05).abs() < 1e-3, "y blends frames 0 and 1");
    }

    #[test]
    fn rejects_wrong_sizes() {
        assert!(OceanSim::from_bytes(&[0; 12], vec![0.0], 780.0).is_none());
    }
}
