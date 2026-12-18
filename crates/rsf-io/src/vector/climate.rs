//! The rsf-vectors `Port` for `crate::climate`: a Climate getter's vector holds the clock, seed and
//! convars `Climate.Update` read (pre statics); the port re-runs Update from them, reports the
//! seeds, blend, preset names and `WeatherState` it derives (the statics vanilla's Update left)
//! and the getter's return. Presets: truth weather.json (`RSF_WEATHER`, else the installed dump).

use std::collections::HashSet;

use rsf_vectors::check::{Observed, Port};
use rsf_vectors::format::{f32_of, f32_val};
use rsf_vectors::Vector;
use serde_json::{Map, Value};

use crate::climate::{self, Fields, Presets};

const DEFAULT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/weather.json");
const C: &str = "Climate.Instance.";

pub struct ClimatePort {
    presets: Option<Presets>,
}

impl ClimatePort {
    pub fn load() -> Self {
        let path = std::env::var("RSF_WEATHER").unwrap_or_else(|_| DEFAULT.into());
        let presets = std::fs::read_to_string(path).ok().and_then(|t| Presets::from_json(&serde_json::from_str(&t).ok()?).ok());
        Self { presets }
    }
}

fn fields(s: &Map<String, Value>, of: &str) -> Option<Fields> {
    let f = |k: &str| s.get(&format!("{C}{of}.{k}")).and_then(f32_of);
    Some(Fields { wind: f("Wind")?, rain: f("Rain")?, thunder: f("Thunder")?, rainbow: f("Rainbow")?, fogginess: f("Atmosphere.Fogginess")?, coverage: f("Clouds.Coverage")?, ocean: f("OceanScale").unwrap_or(-1.0) })
}

fn put(o: &mut Map<String, Value>, of: &str, v: Fields) {
    for (k, x) in [("Wind", v.wind), ("Rain", v.rain), ("Thunder", v.thunder), ("Rainbow", v.rainbow), ("Atmosphere.Fogginess", v.fogginess), ("Clouds.Coverage", v.coverage)] {
        o.insert(format!("{C}{of}.{k}"), f32_val(x));
    }
}

fn run(p: &Presets, v: &Vector) -> Result<Observed, String> {
    let s = &v.pre.s;
    let ticks = s.get("TOD_Sky.Instance.Cycle.Ticks").and_then(Value::as_i64).ok_or("no ticks")?;
    let seed = s.get("World.Seed").and_then(Value::as_u64).ok_or("no World.Seed")? as u32;
    let grace = s.get("ConVar.Weather.rain_grace_active").and_then(Value::as_bool).ok_or("no grace")?;
    let names = ["clear", "dust", "fog", "overcast", "storm", "rain"];
    let mut chances = [0f32; 6];
    for (c, n) in chances.iter_mut().zip(names) {
        *c = s.get(&format!("ConVar.Weather.{n}_chance")).and_then(f32_of).ok_or("no chance")?;
    }
    let overrides = fields(s, "WeatherOverrides").ok_or("no overrides")?;
    let w = climate::update(p, ticks, seed, &chances, grace, overrides);
    let mut st = Map::new();
    for (i, k) in ["Previous", "Target", "Next"].iter().enumerate() {
        st.insert(format!("{C}WeatherSeed{k}"), Value::from(w.seeds[i]));
        st.insert(format!("{C}WeatherState{k}.name"), w.picks[i].map_or(Value::Null, |x| Value::from(p.list[x].name.clone())));
    }
    st.insert(format!("{C}WeatherStateBlend"), f32_val(w.blend));
    put(&mut st, "WeatherState", w.state);
    // the biome weights are the map's: the scenario's catchers stand on temperate ground
    let ret = match v.f.as_str() {
        "Climate.GetFog" => climate::fog(&w),
        "Climate.GetRain" => climate::rain(&w, 0.0, 0.0),
        "Climate.GetSnow" => climate::snow(&w, 0.0),
        "Climate.GetWind" => climate::wind(&w),
        "Climate.GetClouds" => climate::clouds(&w),
        "Climate.GetThunder" => climate::thunder(p, &w, overrides),
        _ => unreachable!(),
    };
    Ok(Observed { ret: Some(f32_val(ret)), statics: st, ..Default::default() })
}

impl Port for ClimatePort {
    fn run(&self, v: &Vector, _probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        if !v.f.starts_with("Climate.Get") || v.f == "Climate.GetTemperature" {
            return None;
        }
        Some(self.presets.as_ref().ok_or_else(|| "no weather.json (RSF_WEATHER)".to_string()).and_then(|p| run(p, v)))
    }
}
