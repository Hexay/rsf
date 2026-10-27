//! Scene files (`data/fidelity/*.toml`): one run's viewpoints, environment and pass thresholds.
//! Format and field meanings: docs/client/FIDELITY.md § Scene files.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct SceneFile {
    pub run: Run,
    #[serde(default)]
    pub defaults: Defaults,
    #[serde(rename = "scene", default)]
    pub scenes: Vec<SceneDef>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Run {
    /// The `.map` both clients render; the server's `+rsf.map` must be the same file.
    pub map: String,
    /// Key into `data/fidelity/presets.toml`.
    pub preset: String,
    /// Vertical FOV, degrees (`graphics.fov`; not server-settable, so one value per run).
    pub fov: f32,
    pub width: u32,
    pub height: u32,
    /// JSONL the director appends to and the capture side tails.
    pub signal_file: PathBuf,
    /// After the first player wakes: world streaming and shader warm-up.
    #[serde(default = "default_start_delay")]
    pub start_delay_ms: u64,
    /// How long a scene stays put after its `capture` signal.
    #[serde(default = "default_hold")]
    pub hold_ms: u64,
}

#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    pub time: Option<f32>,
    pub date: Option<[u32; 3]>,
    pub settle_ms: Option<u64>,
    pub engine_time: Option<f32>,
    #[serde(default)]
    pub weather: BTreeMap<String, f32>,
    #[serde(default)]
    pub masks: Vec<[f32; 4]>,
    #[serde(default)]
    pub pass: PassToml,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct SceneDef {
    pub name: String,
    /// Feet position: `[x, z]` (on the terrain) or `[x, y, z]`, Unity world space.
    pub pos: Vec<f32>,
    /// Unity degrees: yaw 0 = +z, 90 = +x; pitch positive looks down.
    pub yaw: f32,
    #[serde(default)]
    pub pitch: f32,
    pub time: Option<f32>,
    pub date: Option<[u32; 3]>,
    pub settle_ms: Option<u64>,
    pub engine_time: Option<f32>,
    /// Merged over the defaults' weather.
    #[serde(default)]
    pub weather: BTreeMap<String, f32>,
    /// Added to the defaults' masks.
    #[serde(default)]
    pub masks: Vec<[f32; 4]>,
    #[serde(default)]
    pub pass: PassToml,
}

/// Thresholds as written; unset ones fall back to the defaults, then to [`Thresholds::default`].
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct PassToml {
    pub de_mean: Option<f64>,
    pub de_p95: Option<f64>,
    pub ssim: Option<f64>,
    pub edge_f1: Option<f64>,
    pub shift_px: Option<f64>,
    pub scale_err: Option<f64>,
    pub parallax_px: Option<f64>,
    pub exposure_ev: Option<f64>,
}

/// Pass limits per metric (definitions: `metrics`); `max` unless named `min`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    pub de_mean: f64,
    pub de_p95: f64,
    /// min
    pub ssim: f64,
    /// min
    pub edge_f1: f64,
    pub shift_px: f64,
    pub scale_err: f64,
    pub parallax_px: f64,
    pub exposure_ev: f64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            de_mean: 6.0,
            de_p95: 18.0,
            ssim: 0.75,
            edge_f1: 0.55,
            shift_px: 2.0,
            scale_err: 0.01,
            parallax_px: 1.5,
            exposure_ev: 0.15,
        }
    }
}

impl Thresholds {
    fn overlay(mut self, p: &PassToml) -> Self {
        let set = |dst: &mut f64, v: Option<f64>| {
            if let Some(v) = v {
                *dst = v;
            }
        };
        set(&mut self.de_mean, p.de_mean);
        set(&mut self.de_p95, p.de_p95);
        set(&mut self.ssim, p.ssim);
        set(&mut self.edge_f1, p.edge_f1);
        set(&mut self.shift_px, p.shift_px);
        set(&mut self.scale_err, p.scale_err);
        set(&mut self.parallax_px, p.parallax_px);
        set(&mut self.exposure_ev, p.exposure_ev);
        self
    }
}

/// A scene with every default applied.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub name: String,
    /// y NaN: stand on the terrain.
    pub pos: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    /// Hours, 0..24.
    pub time: f32,
    /// year, month, day.
    pub date: [u32; 3],
    pub settle_ms: u64,
    /// Seconds: EnvSync's `engineTime`, pinned by the director; the clouds' wind-scroll clock.
    pub engine_time: f32,
    /// `weather.<key>` replicated convar overrides.
    pub weather: BTreeMap<String, f32>,
    /// `[x, y, w, h]` as fractions of the frame; excluded from every metric.
    pub masks: Vec<[f32; 4]>,
    pub pass: Thresholds,
}

const DEFAULT_TIME: f32 = 12.0;
const DEFAULT_DATE: [u32; 3] = [2024, 6, 1];
const DEFAULT_SETTLE_MS: u64 = 4000;
/// Non-zero so the wind scroll is exercised (2.25 m/s Clear wind: 270 m of detail scroll).
const DEFAULT_ENGINE_TIME: f32 = 120.0;

fn default_start_delay() -> u64 {
    20_000
}

fn default_hold() -> u64 {
    1500
}

impl SceneFile {
    pub fn parse(text: &str) -> Result<Self, String> {
        let f: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        f.validate()?;
        Ok(f)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn validate(&self) -> Result<(), String> {
        if self.scenes.is_empty() {
            return Err("no [[scene]]".into());
        }
        if !(1.0..179.0).contains(&self.run.fov) || self.run.width == 0 || self.run.height == 0 {
            return Err("run: fov must be in 1..179 and width/height non-zero".into());
        }
        let mut seen = std::collections::HashSet::new();
        for s in &self.scenes {
            if !seen.insert(s.name.as_str()) {
                return Err(format!("duplicate scene name {}", s.name));
            }
            if s.name.is_empty()
                || !s
                    .name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
            {
                return Err(format!("scene name {:?}: use [A-Za-z0-9_-]", s.name));
            }
            if !matches!(s.pos.len(), 2 | 3) {
                return Err(format!("{}: pos wants [x, z] or [x, y, z]", s.name));
            }
            let t = s.time.or(self.defaults.time).unwrap_or(DEFAULT_TIME);
            if !(0.0..24.0).contains(&t) {
                return Err(format!("{}: time {t} outside 0..24", s.name));
            }
            for m in self.defaults.masks.iter().chain(&s.masks) {
                let ok = m.iter().all(|v| (0.0..=1.0).contains(v))
                    && m[0] + m[2] <= 1.0
                    && m[1] + m[3] <= 1.0;
                if !ok {
                    return Err(format!("{}: mask {m:?} is not inside [0,1]", s.name));
                }
            }
        }
        Ok(())
    }

    /// Every scene with defaults applied, in file order.
    pub fn resolve(&self) -> Vec<Scene> {
        let d = &self.defaults;
        let base = Thresholds::default().overlay(&d.pass);
        self.scenes
            .iter()
            .map(|s| {
                let mut weather = d.weather.clone();
                weather.extend(s.weather.iter().map(|(k, v)| (k.clone(), *v)));
                let pos = match s.pos[..] {
                    [x, z] => [x, f32::NAN, z],
                    [x, y, z] => [x, y, z],
                    _ => [f32::NAN; 3],
                };
                Scene {
                    name: s.name.clone(),
                    pos,
                    yaw: s.yaw,
                    pitch: s.pitch,
                    time: s.time.or(d.time).unwrap_or(DEFAULT_TIME),
                    date: s.date.or(d.date).unwrap_or(DEFAULT_DATE),
                    settle_ms: s.settle_ms.or(d.settle_ms).unwrap_or(DEFAULT_SETTLE_MS),
                    engine_time: s.engine_time.or(d.engine_time).unwrap_or(DEFAULT_ENGINE_TIME),
                    weather,
                    masks: d.masks.iter().chain(&s.masks).copied().collect(),
                    pass: base.overlay(&s.pass),
                }
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "scenes_tests.rs"]
mod tests;
