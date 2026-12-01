//! Per-world truth (tools/truth WorldBoundsDump; dump with the world's `SEED`/`SIZE`), floats as hex bits:
//! `validbounds.<size>.<seed>.json` — the scene's `ValidBounds.worldBounds` and
//! `TutorialIsland.TutorialBoundsSize`; `monumenttags.<size>.<seed>.json` — `TerrainMeta.Path.Monuments`
//! in list order (each MonumentInfo's `transform.position`) and `PreventBuildingMonumentTag.All`.

use rsf_physics::{Vec3, v3};
use serde_json::Value;

use crate::Error;

pub fn valid_bounds_file(size: u32, seed: u32) -> String {
    format!("validbounds.{size}.{seed}.json")
}

pub fn monument_tags_file(size: u32, seed: u32) -> String {
    format!("monumenttags.{size}.{seed}.json")
}

fn bits(v: &Value) -> Option<f32> {
    v.as_str().and_then(|s| u32::from_str_radix(s, 16).ok()).map(f32::from_bits)
}

fn vec(v: &Value) -> Option<Vec3> {
    let a = v.as_array()?;
    Some(v3(bits(a.first()?)?, bits(a.get(1)?)?, bits(a.get(2)?)?))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_bounds() {
        let j = r#"{"present":true,"center":["00000000","00000000","00000000"],"extents":["44fa0000","44fa0000","44fa0000"],"tutorialBoundsSize":"43c80000"}"#;
        let b = ValidBoundsData::from_json(j).unwrap();
        assert_eq!(b.world_bounds, Some((v3(0.0, 0.0, 0.0), v3(2000.0, 2000.0, 2000.0))));
        assert_eq!(b.tutorial_bounds_size, 400.0);
        let none = ValidBoundsData::from_json(r#"{"present":false,"tutorialBoundsSize":"43c80000"}"#).unwrap();
        assert_eq!(none.world_bounds, None);
        assert_eq!(valid_bounds_file(1000, 12345), "validbounds.1000.12345.json");
    }

    #[test]
    fn monument_tags() {
        let j = r#"{"monuments":[{"alive":true,"$root":"a.prefab","position":["3f800000","00000000","40000000"]},{"alive":false}],
            "tags":[{"$path":"a.prefab/vol","position":["3f800000","00000000","40000000"],"autoFindMonument":true,"attached":null,"closest":0},
                    {"$path":"b","position":["00000000","00000000","00000000"],"autoFindMonument":false,"attached":0,"closest":null}]}"#;
        let t = MonumentTags::from_json(j).unwrap();
        assert_eq!(t.monuments, [Some(v3(1.0, 0.0, 2.0)), None]);
        assert_eq!(t.roots[0], "a.prefab");
        assert!(t.tags[0].auto_find_monument);
        assert_eq!((t.tags[0].attached, t.tags[0].closest), (None, Some(0)));
        assert_eq!((t.tags[1].attached, t.tags[1].closest), (Some(0), None));
        assert_eq!(monument_tags_file(2000, 2026), "monumenttags.2000.2026.json");
    }
}
