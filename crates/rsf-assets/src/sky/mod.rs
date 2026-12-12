//! Sky, weather, climate and post settings from the client's procedural-map scene: the TOD_Sky
//! component ("Time of Day" asset), TOD_Time, the global post Volumes, and Rust's Climate (world
//! asset scene) with the WeatherPreset assets it lists. Reading only; the maths that uses them
//! lives in rsf-game's sky and lighting modules.

pub mod clouds;
pub mod gradient;
pub mod post;
pub mod time;
pub mod tod;
pub mod weather;

use crate::behaviour;
use crate::object::Value;
use crate::reader::bad;
use crate::resolve::Resolver;
use std::io;
use tod::TodSky;
use weather::{Climate, WeatherPreset};

/// The scene the client loads for procedural (and most custom) maps.
pub const SCENE: &str = "BuildPlayer-Procedural Map";
/// The asset scene holding the world's Climate component.
pub const WORLD_SCENE: &str = "BuildPlayer-AssetScene-world";

#[derive(Debug, Clone, PartialEq)]
pub struct SkyData {
    pub tod: TodSky,
    /// TOD_Time.DayLengthInMinutes (the client's clock between EnvSync updates).
    pub day_length_minutes: Option<f32>,
    pub time: Option<time::TodTime>,
    pub climate: Option<Climate>,
    /// Climate.WeatherPresets in list order (the order weather selection indexes).
    pub presets: Vec<WeatherPreset>,
    /// Enabled global post Volumes, lowest priority first.
    pub volumes: Vec<post::Volume>,
    /// The sharpen/vignette Volume the client toggles (`post::sharpen_vignette_volume`).
    pub sharpen_vignette: Option<post::Volume>,
}

pub fn load<B: AsRef<[u8]>>(res: &Resolver<'_, B>) -> io::Result<SkyData> {
    let id = res
        .cab(SCENE)
        .ok_or_else(|| bad(format!("no section {SCENE:?} in the client bundles")))?;
    let mut found = behaviour::in_section(res, id, &["TOD_Sky", "TOD_Time"])?;
    let world = res.cab(WORLD_SCENE);
    if let Some(w) = world {
        found.extend(behaviour::in_section(res, w, &["Climate"])?);
    }
    let field = |script: &str| -> io::Result<Option<(Value<'_>, crate::SectionId)>> {
        found
            .iter()
            .find(|b| b.script.rsplit('.').next() == Some(script))
            .map(|b| Ok((behaviour::fields(res, b.at)?, b.at.section)))
            .transpose()
    };
    let (tod, _) = field("TOD_Sky")?.ok_or_else(|| bad(format!("{SCENE}: no TOD_Sky")))?;
    let time = field("TOD_Time")?.map(|(v, _)| time::TodTime::read(&v));
    let day_length_minutes = time.as_ref().map(|t| t.day_length_minutes);
    let climate_v = field("Climate")?;
    let mut presets = Vec::new();
    if let Some((v, section)) = &climate_v
        && let Some(list) = v.get("WeatherPresets").and_then(Value::as_array)
    {
        for r in list.iter().filter_map(Value::as_asset_ref) {
            if let Some(at) = res.resolve(*section, r)? {
                presets.push(WeatherPreset::read(&behaviour::fields(res, at)?));
            }
        }
    }
    Ok(SkyData {
        tod: TodSky::read(&tod),
        day_length_minutes,
        time,
        climate: climate_v.as_ref().map(|(v, _)| Climate::read(v)),
        presets,
        volumes: post::scene_volumes(res, id)?,
        sharpen_vignette: post::sharpen_vignette_volume(res, id)?,
    })
}
