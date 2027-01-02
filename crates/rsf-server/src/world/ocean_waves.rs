//! port: OceanSimulation's CPU wave heights (`water_points`) — `Update`'s frame and spectrum
//! pick, `GetHeightBatch` (`GetHeightBatchedJob`, Burst: f32 per op), `GetHeightAttenuation`,
//! `MaxLevel` — over truth ocean.json and its `<name>.physicsdata.dat`. Without them the sea is calm.
//! TODO(exact): the deep-sea simulation (`DeepSeaWeatherState`); `WaterSystem.Update` vs
//! `Climate.Update` order within a frame (ours reads this frame's weather).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use bevy_ecs::prelude::*;
use rsf_unity::{mathf, umath};
use serde_json::Value;

const SIZE: i32 = 256;
const FRAMES: usize = 72;
const TEXELS: usize = 65536;
/// `OceanDisplacementShort3`'s `short2float` and `precision`.
const SHORT2FLOAT: f32 = 3.051944e-5;
const PRECISION: f32 = 20.0;

/// `OceanSettings` and its baked frames, as `NativeOceanDisplacementShort3` holds them.
pub struct Ocean {
    one_over_octave0: f32,
    ranges: Vec<f32>,
    beauforts: Vec<f32>,
    distance_atten: f32,
    depth_atten: f32,
    data: Vec<[i16; 3]>,
}

/// What `OceanSimulation.Update` leaves for a batch.
#[derive(Debug, Clone, Copy)]
pub struct Pick {
    frame0: usize,
    frame1: usize,
    frame_blend: f32,
    spectrum0: usize,
    spectrum1: usize,
    spectrum_blend: f32,
}

fn hex(v: &Value) -> Option<f32> {
    v.as_str().and_then(|s| u32::from_str_radix(s, 16).ok()).map(f32::from_bits)
}

fn hexes(v: &Value) -> Option<Vec<f32>> {
    v.as_array()?.iter().map(hex).collect()
}

impl Ocean {
    fn load(truth: &Path) -> Result<Self, String> {
        let path = truth.join("ocean.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = v["name"].as_str().ok_or("ocean.json: no oceanSettings")?;
        let octaves = hexes(&v["octaveScales"]).ok_or("ocean.json: octaveScales")?;
        let beauforts = hexes(&v["beauforts"]).ok_or("ocean.json: beauforts")?;
        let dat = truth.join(format!("{name}.physicsdata.dat"));
        let bytes = std::fs::read(&dat).map_err(|e| format!("{}: {e}", dat.display()))?;
        if bytes.len() != beauforts.len() * FRAMES * TEXELS * 6 {
            return Err(format!("{}: {} bytes for {} spectra", dat.display(), bytes.len(), beauforts.len()));
        }
        let data = bytes.as_chunks::<6>().0.iter().map(|c| std::array::from_fn(|i| i16::from_le_bytes([c[2 * i], c[2 * i + 1]]))).collect();
        Ok(Self {
            one_over_octave0: 1.0 / *octaves.first().ok_or("ocean.json: octaveScales empty")?,
            ranges: hexes(&v["spectrumRanges"]).ok_or("ocean.json: spectrumRanges")?,
            beauforts,
            distance_atten: hex(&v["distanceAttenuationFactor"]).ok_or("ocean.json: distanceAttenuationFactor")?,
            depth_atten: hex(&v["depthAttenuationFactor"]).ok_or("ocean.json: depthAttenuationFactor")?,
            data,
        })
    }

    /// port: OceanSimulation.Update(float,float,float) — `FindFrames(time % 18)`, `FindSpectra(beaufort)`.
    #[crate::probe::hit]
    pub fn update(&self, time: f32, beaufort: f32) -> Pick {
        let t = time % 18.0;
        let f0 = rsf_unity::cast::f32_i32(umath::floor(t * 4.0));
        let frame_blend = umath::remap(f0 as f32 * 0.25, (f0 + 1) as f32 * 0.25, 0.0, 1.0, t);
        let (spectrum0, spectrum1, spectrum_blend) = self.find_spectra(beaufort);
        Pick { frame0: f0 as usize, frame1: (f0 as usize + 1) % FRAMES, frame_blend, spectrum0, spectrum1, spectrum_blend }
    }

    /// port: OceanSimulation.FindSpectra
    #[crate::probe::hit]
    fn find_spectra(&self, beaufort: f32) -> (usize, usize, f32) {
        let b = mathf::clamp(beaufort, 0.0, 10.0);
        for i in 1..self.beauforts.len() {
            let (lo, hi) = (self.beauforts[i - 1], self.beauforts[i]);
            if b >= lo && b <= hi {
                return (i - 1, i, umath::remap(lo, hi, 0.0, 1.0, b));
            }
        }
        (0, 0, 0.0)
    }

    /// port: OceanSimulation.MaxLevel
    #[crate::probe::hit]
    pub fn max_level(&self, p: &Pick) -> f32 {
        mathf::lerp(self.ranges[p.spectrum0], self.ranges[p.spectrum1], p.spectrum_blend)
    }

    /// port: OceanSimulation.GetHeightAttenuation(float,float)
    #[crate::probe::hit]
    pub fn attenuation(&self, shore: f32, terrain_height: f32) -> f32 {
        mathf::clamp01(shore / self.distance_atten) * mathf::clamp01(mathf::abs(terrain_height) / self.depth_atten)
    }

    /// `NativeOceanDisplacementShort3.ReadOnly[x, y, z]`: index `z * spectra * frames + y * spectra + x`
    /// over the file's bytes as loaded (vanilla's own layout; don't "fix" it).
    fn sample(&self, spectrum: usize, frame: usize, texel: usize) -> [f32; 3] {
        let n = self.beauforts.len();
        self.data[texel * n * FRAMES + frame * n + spectrum].map(|s| SHORT2FLOAT * s as f32 * PRECISION)
    }

    /// port: GetHeightBatchedJob.GetDisplacementFromSimData
    #[crate::probe::hit]
    fn sim(&self, p: &Pick, x: i32, z: i32) -> [f32; 3] {
        let k = (x * SIZE + z) as usize;
        let at = |frame| {
            let (a, b) = (self.sample(p.spectrum0, frame, k), self.sample(p.spectrum1, frame, k));
            std::array::from_fn(|i| umath::lerp(a[i], b[i], p.spectrum_blend))
        };
        let (start, end): ([f32; 3], [f32; 3]) = (at(p.frame0), at(p.frame1));
        std::array::from_fn(|i| umath::lerp(start[i], end[i], p.frame_blend))
    }

    /// port: GetHeightBatchedJob.GetDisplacement(float,float)
    #[crate::probe::hit]
    fn displacement(&self, p: &Pick, x: f32, z: f32) -> [f32; 3] {
        let (nx, nz) = (x * self.one_over_octave0, z * self.one_over_octave0);
        let (nx, nz) = (nx - umath::floor(nx), nz - umath::floor(nz));
        let (fx, fz) = (nx * 256.0 - 0.5, nz * 256.0 - 0.5);
        let (ix, iz) = (rsf_unity::cast::f32_i32(umath::floor(fx)), rsf_unity::cast::f32_i32(umath::floor(fz)));
        let (t, t2) = (fx - ix as f32, fz - iz as f32);
        let (mx, mz) = (ix % SIZE, iz % SIZE);
        let (x0, z0, x1, z1) = ((mx + SIZE) % SIZE, (mz + SIZE) % SIZE, (mx + 1 + SIZE) % SIZE, (mz + 1 + SIZE) % SIZE);
        let (a, b, c, d) = (self.sim(p, x0, z0), self.sim(p, x1, z0), self.sim(p, x0, z1), self.sim(p, x1, z1));
        let start: [f32; 3] = std::array::from_fn(|i| umath::lerp(a[i], b[i], t));
        let end: [f32; 3] = std::array::from_fn(|i| umath::lerp(c[i], d[i], t));
        std::array::from_fn(|i| umath::lerp(start[i], end[i], t2))
    }

    /// port: GetHeightBatchedJob.GetHeightRaw — three displacement inversions, then the height.
    #[crate::probe::hit]
    pub fn height_raw(&self, p: &Pick, x: f32, z: f32) -> f32 {
        let mut d = self.displacement(p, x, z);
        for _ in 0..2 {
            d = self.displacement(p, x - d[0], z - d[2]);
        }
        self.displacement(p, x - d[0], z - d[2])[1]
    }
}

/// The ocean by truth dir, loaded once per process (a leaked table; tests share it).
static LOADED: Mutex<Vec<(PathBuf, Option<&'static Ocean>)>> = Mutex::new(Vec::new());

/// The truth dir's ocean, if dumped.
pub(super) fn of(world: &World) -> Option<&'static Ocean> {
    loaded(&world.get_resource::<crate::config::ServerConfig>()?.truth)
}

/// Starts reading `truth`'s ocean on a thread; a reader meanwhile waits for it.
pub(crate) fn read_ahead(truth: &Path) {
    let truth = truth.to_path_buf();
    std::thread::spawn(move || loaded(&truth));
}

fn loaded(truth: &Path) -> Option<&'static Ocean> {
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, o)) = loaded.iter().find(|(p, _)| p == truth) {
        return *o;
    }
    let o = match Ocean::load(truth) {
        Ok(o) => Some(&*Box::leak(Box::new(o))),
        Err(e) => {
            tracing::debug!("ocean waves: {e}; the sea is calm");
            None
        }
    };
    loaded.push((truth.to_path_buf(), o));
    o
}

/// Which `WaterSystem.Update` a reader sees: it runs after a frame's fixed steps and before
/// `ServerMgr.Update` (det-q-presence frame 532's `waterLevel` holds frame 529's waves, not 528's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waves {
    /// A fixed step's: the previous frame's.
    FixedStep,
    /// `ServerMgr.Update`'s: this frame's.
    Update,
}

impl Waves {
    /// What the code running now sees: a fixed step's or not.
    pub fn now(world: &World) -> Self {
        if crate::clocks::fixed::in_step(world) { Self::FixedStep } else { Self::Update }
    }
}

/// The pick a reader sees: `WaveTime = realtimeSinceStartup` at its `WaterSystem.Update`
/// (`Water.scaled_time` and `Weather.ocean_time` at their defaults) and the Climate's mainland
/// `OceanScale`. None without weather presets.
pub(super) fn pick(world: &World, ocean: &Ocean, waves: Waves) -> Option<Pick> {
    // Gotcha: not `start::time`, a fixed step's own: that lies up to a frame before its frame's
    let now = crate::determinism::start::frame_time(world);
    let recorded = world.get_resource::<crate::gather::pins::SpawnPins>().map(|p| (p.clocks.wave_time, p.clocks.ocean_scale));
    let (recorded_time, recorded_scale) = recorded.unwrap_or_default();
    // TODO(exact): an `Update` reader in a replay's long frame reads a skew taken after that frame's commands
    let wave_time = recorded_time.unwrap_or_else(|| match waves {
        Waves::Update => crate::sim::real_time(world, now),
        Waves::FixedStep => match crate::clocks::fixed::frame_before_step(world) {
            Some(frame) => crate::sim::frame_start_real_time(world, frame),
            // no frame came before the first
            None => crate::sim::real_time(world, now - crate::determinism::start::delta(world)).max(0.0),
        },
    });
    let beaufort = recorded_scale.or_else(|| crate::metabolism::weather::ocean_scale(world))?;
    tracing::trace!("ocean waves: time {wave_time} beaufort {beaufort}");
    Some(ocean.update(wave_time, beaufort))
}
