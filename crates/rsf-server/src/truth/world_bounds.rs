//! Per-world truth (tools/truth WorldBoundsDump; dump with the world's `SEED`/`SIZE`), floats as hex bits:
//! `validbounds.<size>.<seed>.json` — the scene's `ValidBounds.worldBounds` and
//! `TutorialIsland.TutorialBoundsSize`; `monumenttags.<size>.<seed>.json` — `TerrainMeta.Path.Monuments`
//! in list order (each MonumentInfo's `transform.position`, `displayPhrase`) and `PreventBuildingMonumentTag.All`.
//! The hex-bit helpers here serve the other per-world readers (spawn_points, env_volumes).

use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value;

use crate::Error;

pub fn valid_bounds_file(size: u32, seed: u32) -> String {
    format!("validbounds.{size}.{seed}.json")
}

pub fn monument_tags_file(size: u32, seed: u32) -> String {
    format!("monumenttags.{size}.{seed}.json")
}

pub(crate) fn bits(v: &Value) -> Option<f32> {
    v.as_str().and_then(|s| u32::from_str_radix(s, 16).ok()).map(f32::from_bits)
}

pub(crate) fn vec(v: &Value) -> Option<Vec3> {
    let a = v.as_array()?;
    Some(v3(bits(a.first()?)?, bits(a.get(1)?)?, bits(a.get(2)?)?))
}

pub(crate) fn rot(v: &Value) -> Option<Quat> {
    let a = v.as_array()?;
    Some(quat(bits(a.first()?)?, bits(a.get(1)?)?, bits(a.get(2)?)?, bits(a.get(3)?)?))
}

/// `ValidBounds.worldBounds` (center, extents); `None` when the scene had no ValidBounds.
#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Copy, PartialEq)]
pub struct ValidBoundsData {
    pub world_bounds: Option<(Vec3, Vec3)>,
    pub tutorial_bounds_size: f32,
}

impl ValidBoundsData {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| format!("validbounds: {m}");
        let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        let world_bounds = if v["present"].as_bool() == Some(true) {
            Some((vec(&v["center"]).ok_or_else(|| bad("center"))?, vec(&v["extents"]).ok_or_else(|| bad("extents"))?))
        } else {
            None
        };
        Ok(ValidBoundsData { world_bounds, tutorial_bounds_size: bits(&v["tutorialBoundsSize"]).ok_or_else(|| bad("tutorialBoundsSize"))? })
    }
}

/// Any map's: `ValidBounds` sits in shared.prefab, whatever the world.
pub const ANY_VALID_BOUNDS: &str = "validbounds.json";

/// `dir`'s validbounds file for the world, else [`ANY_VALID_BOUNDS`]; `None` when both are absent.
pub fn load_valid_bounds(dir: &std::path::Path, size: u32, seed: u32) -> Result<Option<ValidBoundsData>, Error> {
    match std::fs::read_to_string(dir.join(valid_bounds_file(size, seed))).or_else(|_| std::fs::read_to_string(dir.join(ANY_VALID_BOUNDS))) {
        Ok(text) => ValidBoundsData::from_json(&text).map(Some),
        Err(_) => Ok(None),
    }
}

/// One `PreventBuildingMonumentTag`; monument fields index [`MonumentTags::monuments`].
#[derive(Debug, Clone, PartialEq)]
pub struct MonumentTag {
    pub path: String,
    pub position: Vec3,
    pub auto_find_monument: bool,
    /// `AttachedMonument` at dump time (boot's `GetAttachedMonument` calls may have filled it).
    pub attached: Option<usize>,
    /// `TerrainMeta.Path.FindClosest(Monuments, position)` in vanilla.
    pub closest: Option<usize>,
}

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default, PartialEq)]
pub struct MonumentTags {
    /// `TerrainMeta.Path.Monuments` positions in list order; `None` = a Unity-null entry (skipped by FindClosest).
    pub monuments: Vec<Option<Vec3>>,
    /// Monument root (prefab path) per entry, parallel to `monuments`.
    pub roots: Vec<String>,
    /// `displayPhrase` (token, english) per entry, parallel to `monuments`; `None` = a null entry or an older dump.
    pub display: Vec<Option<(String, String)>>,
    pub tags: Vec<MonumentTag>,
}

impl MonumentTags {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| format!("monumenttags: {m}");
        let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        let mut out = MonumentTags::default();
        for m in v["monuments"].as_array().ok_or_else(|| bad("no monuments"))? {
            let alive = m["alive"].as_bool().unwrap_or(false);
            out.monuments.push(if alive { Some(vec(&m["position"]).ok_or_else(|| bad("monument position"))?) } else { None });
            out.roots.push(m["$root"].as_str().unwrap_or_default().to_owned());
            let phrase = |k: &str| m[k].as_str().map(str::to_owned);
            out.display.push(phrase("displayToken").zip(phrase("displayEnglish")));
        }
        let index = |x: &Value| x.as_u64().map(|i| i as usize);
        for t in v["tags"].as_array().ok_or_else(|| bad("no tags"))? {
            out.tags.push(MonumentTag {
                path: t["$path"].as_str().unwrap_or_default().to_owned(),
                position: vec(&t["position"]).ok_or_else(|| bad("tag position"))?,
                auto_find_monument: t["autoFindMonument"].as_bool().unwrap_or(false),
                attached: index(&t["attached"]),
                closest: index(&t["closest"]),
            });
        }
        Ok(out)
    }
}
