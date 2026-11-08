//! `--climate-out FILE`: `Climate`'s per-biome `ClimateParameters.Temperature` curves from the
//! world asset scene, the input of `Climate.GetTemperature` (docs/server/METABOLISM.md).

use rsf_assets::{Resolver, Value, behaviour, sky};
use serde_json::{Value as Json, json};

const BIOMES: [&str; 6] = ["Arid", "Temperate", "Tundra", "Arctic", "Jungle", "DeepSea"];

/// `AnimationCurve.m_Curve` as `[time, value, inSlope, outSlope]` keys.
fn keys(curve: Option<&Value<'_>>) -> Json {
    let list = curve.and_then(|c| c.get("m_Curve")).and_then(Value::as_array);
    let f = |k: &Value<'_>, name: &str| k.get(name).and_then(Value::as_f64).unwrap_or(f64::NAN);
    Json::Array(
        list.into_iter()
            .flatten()
            .map(|k| json!([f(k, "time"), f(k, "value"), f(k, "inSlope"), f(k, "outSlope")]))
            .collect(),
    )
}

pub fn bake(res: &Resolver<'_>) -> Result<Json, String> {
    let id = res
        .cab(sky::WORLD_SCENE)
        .ok_or(format!("no section {:?} in these bundles", sky::WORLD_SCENE))?;
    let found = behaviour::in_section(res, id, &["Climate"]).map_err(|e| e.to_string())?;
    let b = found.first().ok_or("no Climate component")?;
    let v = behaviour::fields(res, b.at).map_err(|e| e.to_string())?;
    let mut out = serde_json::Map::new();
    for name in BIOMES {
        let p = v.get(name);
        out.insert(name.into(), json!({ "temperature": keys(p.and_then(|p| p.get("Temperature"))) }));
    }
    out.insert("tod_time".into(), tod_time(res)?);
    Ok(Json::Object(out))
}

/// The map scene's `TOD_Time`: how `TOD_Sky.Cycle.Hour` progresses — `DayLengthInMinutes` and
/// `TimeCurve` as `ApproximateCurve` samples it at linear hours 0..=24 (identity without the curve).
fn tod_time(res: &Resolver<'_>) -> Result<Json, String> {
    let id = res.cab(sky::SCENE).ok_or(format!("no section {:?} in these bundles", sky::SCENE))?;
    let found = behaviour::in_section(res, id, &["TOD_Time"]).map_err(|e| e.to_string())?;
    let b = found.first().ok_or("no TOD_Time component")?;
    let t = sky::time::TodTime::read(&behaviour::fields(res, b.at).map_err(|e| e.to_string())?);
    let samples: Vec<f32> = if t.use_time_curve { t.samples().to_vec() } else { (0..25).map(|h| h as f32).collect() };
    Ok(json!({ "day_length_minutes": t.day_length_minutes, "progress_time": t.progress_time, "time_curve": samples }))
}
