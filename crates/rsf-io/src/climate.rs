//! Climate's weather state, engine-free: `Climate.Update` picks a seeded preset per 18 game hours
//! (`TOD_Sky.Cycle.Ticks` + `World.Seed`), fades the first 6 hours from the previous one
//! (SmoothStep) and applies the `weather.*` overrides; the getters read that `WeatherState`.
//! Presets: truth `weather.json` (tools/truth WeatherDump.cs). Only the preset fields a server
//! getter reads are modelled. Mono evaluates float expressions in double and rounds at stores.

use serde_json::Value;

const TICKS_PER_WEATHER: i64 = 648_000_000_000;
const TICKS_FADE: i64 = 216_000_000_000;
/// `WeatherPresetType.Clear`.
const CLEAR: i32 = 0;
/// `WeatherPresetType` per chance slot (rain, storm, overcast, fog, dust: `GetWeatherPreset`'s order).
const ROLLS: [(usize, i32); 5] = [(5, 5), (4, 2), (3, 1), (2, 4), (1, 3)];

/// The `WeatherPreset` fields the server reads (`Override`'s "no override" = negative).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fields {
    pub wind: f32,
    pub rain: f32,
    pub thunder: f32,
    pub rainbow: f32,
    pub fogginess: f32,
    pub coverage: f32,
    /// `OceanScale`: the mainland ocean's Beaufort (`WaterSystem.UpdateOceanSimulation`).
    pub ocean: f32,
}

impl Fields {
    /// `WeatherPreset.Reset` (`WeatherOverrides` before any convar).
    pub const NONE: Fields = Fields { wind: -1.0, rain: -1.0, thunder: -1.0, rainbow: -1.0, fogginess: -1.0, coverage: -1.0, ocean: -1.0 };

    fn map(self, o: Fields, f: impl Fn(f32, f32) -> f32) -> Fields {
        Fields {
            wind: f(self.wind, o.wind),
            rain: f(self.rain, o.rain),
            thunder: f(self.thunder, o.thunder),
            rainbow: f(self.rainbow, o.rainbow),
            fogginess: f(self.fogginess, o.fogginess),
            coverage: f(self.coverage, o.coverage),
            ocean: f(self.ocean, o.ocean),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub name: String,
    pub kind: i32,
    pub v: Fields,
}

/// `Climate.WeatherPresets` (list order) and the prefab's `Weather` chances.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Presets {
    pub list: Vec<Preset>,
    /// Clear, dust, fog, overcast, storm, rain.
    pub chances: [f32; 6],
}

fn hex(v: &Value) -> Option<f32> {
    v.as_str().and_then(|s| u32::from_str_radix(s, 16).ok()).map(f32::from_bits)
}

impl Presets {
    /// truth weather.json; a null preset entry (a missing asset) is never picked.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let mut p = Presets::default();
        for (o, c) in p.chances.iter_mut().zip(v["chances"].as_array().ok_or("weather.json: chances")?) {
            *o = hex(c).ok_or("weather.json: chance")?;
        }
        for d in v["presets"].as_array().ok_or("weather.json: presets")? {
            let f = |k: &str| hex(&d[k]).ok_or(format!("weather.json: preset {k}"));
            let Some(kind) = d["type"].as_i64() else { continue };
            p.list.push(Preset {
                name: d["name"].as_str().unwrap_or_default().to_string(),
                kind: kind as i32,
                // dumps before `ocean` read as Reset's -1
                v: Fields {
                    wind: f("wind")?,
                    rain: f("rain")?,
                    thunder: f("thunder")?,
                    rainbow: f("rainbow")?,
                    fogginess: f("fogginess")?,
                    coverage: f("coverage")?,
                    ocean: hex(&d["ocean"]).unwrap_or(-1.0),
                },
            });
        }
        Ok(p)
    }
}

/// What `Climate.Update` leaves: seeds, picks (index into `Presets::list`), blend and state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Weather {
    pub seeds: [u32; 3],
    /// Previous, target, next; `None` = no preset of the rolled type (`Initialized` is false).
    pub picks: [Option<usize>; 3],
    pub blend: f32,
    pub state: Fields,
}

impl Weather {
    /// port: Climate.Initialized (the singleton's presets exist)
    pub fn initialized(&self) -> bool {
        self.picks.iter().all(Option::is_some)
    }
}

pub fn wanghash(x: u32) -> u32 {
    let x = x ^ 61 ^ (x >> 16);
    let x = x.wrapping_mul(9);
    let x = x ^ (x >> 4);
    let x = x.wrapping_mul(668_265_261);
    x ^ (x >> 15)
}

pub fn xorshift(x: &mut u32) -> u32 {
    *x ^= *x << 13;
    *x ^= *x >> 17;
    *x ^= *x << 5;
    *x
}

/// port: Climate.GetSeedFromLong
pub fn seed_from_long(val: i64) -> u32 {
    let m = i64::from(u32::MAX);
    wanghash(wanghash(wanghash(((val % m + m) % m) as u32)))
}

/// port: Climate.GetWeatherPreset(uint) — `grace` = `weather.rain_grace_active`.
/// port: Climate.GetWeatherPreset(uint,WeatherPresetType)
pub fn pick(p: &Presets, mut seed: u32, chances: &[f32; 6], grace: bool) -> Option<usize> {
    let kind = if grace {
        CLEAR
    } else {
        let c = chances.map(f64::from);
        let max = (c[0] + c[1] + c[2] + c[3] + c[4] + c[5]) as f32;
        let roll = (f64::from(xorshift(&mut seed) as f32) * f64::from(2.328_306_4e-10_f32)) as f32;
        let num = f64::from((f64::from(roll) * f64::from(max)) as f32);
        let mut acc = 0.0f64;
        ROLLS.iter().find(|&&(slot, _)| {
            acc += c[slot];
            num < acc
        }).map_or(CLEAR, |&(_, k)| k)
    };
    let of_kind: Vec<usize> = (0..p.list.len()).filter(|&i| p.list[i].kind == kind).collect();
    if of_kind.is_empty() {
        return None;
    }
    Some(of_kind[(xorshift(&mut seed) % of_kind.len() as u32) as usize])
}

pub use rsf_unity::mathf::smooth_step;

use rsf_unity::mathf::inverse_lerp_exact as inverse_lerp;

/// port: Climate.Update
/// port: WeatherPreset.Fade(WeatherPreset,WeatherPreset,float)
/// port: WeatherPreset.Override(WeatherPreset)
pub fn update(p: &Presets, ticks: i64, world_seed: u32, chances: &[f32; 6], grace: bool, overrides: Fields) -> Weather {
    let slot = ticks / TICKS_PER_WEATHER + i64::from(world_seed);
    let blend = inverse_lerp(0.0, TICKS_FADE as f32, (ticks % TICKS_PER_WEATHER) as f32);
    let seeds = [0, 1, 2].map(|i| seed_from_long(slot + i));
    let picks = seeds.map(|s| pick(p, s, chances, grace));
    let mut w = Weather { seeds, picks, blend, state: Fields::default() };
    if let [Some(a), Some(b), _] = picks {
        w.state = p.list[a].v.map(p.list[b].v, |x, y| smooth_step(x, y, blend));
    }
    w.state = w.state.map(overrides, |x, o| if o >= 0.0 { o } else { x });
    w
}

/// port: Climate.GetThunder (DeepSea not modelled)
pub fn thunder(p: &Presets, w: &Weather, overrides: Fields) -> f32 {
    let ([Some(a), Some(b), _], true) = (w.picks, w.initialized()) else { return 0.0 };
    if overrides.thunder >= 0.0 {
        return overrides.thunder;
    }
    let t = f64::from(w.state.thunder);
    let (prev, target) = (p.list[a].v.thunder, p.list[b].v.thunder);
    if (prev > 0.0 && t > 0.5 * f64::from(prev)) || (target > 0.0 && t > 0.5 * f64::from(target)) { w.state.thunder } else { 0.0 }
}

/// port: Climate.GetRain — `arid`/`arctic` = `BiomeMap.GetBiome(position, 1 / 8)` (no portals).
pub fn rain(w: &Weather, arid: f32, arctic: f32) -> f32 {
    if !w.initialized() {
        return 0.0;
    }
    let lerp = (1.0 + (0.5 - 1.0) * f64::from(arid.clamp(0.0, 1.0))) as f32;
    (f64::from(w.state.rain) * f64::from(lerp) * (1.0 - f64::from(arctic))) as f32
}

/// port: Climate.GetSnow (no portals)
pub fn snow(w: &Weather, arctic: f32) -> f32 {
    if !w.initialized() {
        return 0.0;
    }
    (f64::from(w.state.rain) * f64::from(arctic)) as f32
}

/// port: Climate.GetFog
pub fn fog(w: &Weather) -> f32 {
    if w.initialized() { w.state.fogginess } else { 0.0 }
}

/// port: Climate.GetWind
pub fn wind(w: &Weather) -> f32 {
    if w.initialized() { w.state.wind } else { 0.0 }
}

/// port: Climate.GetClouds
pub fn clouds(w: &Weather) -> f32 {
    if w.initialized() { w.state.coverage } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_match_seedrandom() {
        assert_eq!(wanghash(1), 663_891_101);
        let mut x = 1u32;
        assert_eq!(xorshift(&mut x), 270_369);
        assert_eq!(smooth_step(0.0, 1.0, 0.5), 0.5);
    }
}
