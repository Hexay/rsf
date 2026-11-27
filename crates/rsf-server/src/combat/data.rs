//! What the damage model reads from the bundles that the truth dump lacks: placebake's
//! `--combat-out` file (`rsf.combat`, docs/server/COMBAT.md § Data) — SkeletonProperties,
//! ArmorProperties, DamageProperties, and per construction its DirectionProperties and
//! WeakpointProperties.

use std::collections::HashMap;
use std::path::Path;

use bevy_ecs::prelude::Resource;
use rsf_physics::{Quat, Vec3};
use serde::Deserialize;

use crate::Error;
use crate::truth::StringPool;

/// `SkeletonProperties.BoneProperty`.
#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    pub name: String,
    pub area: i32,
}

/// `DirectionProperties` with its root-space pose (`worldPosition`, `worldRotation`).
#[derive(Debug, Clone, PartialEq)]
pub struct DirectionProp {
    pub position: Vec3,
    pub rotation: Quat,
    pub center: Vec3,
    pub extents: Vec3,
    /// `extraProtection` asset name ("" when none).
    pub extra_protection: String,
}

/// `WeakpointProperties`: root-space `worldPosition`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weakpoint {
    pub position: Vec3,
    pub block_when_roof_attached: bool,
}

/// `DamageProperties`: (`HitArea`, multiplier) per bone entry, then the fallback asset.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DamageProps {
    pub bones: Vec<(i32, f32)>,
    pub fallback: Option<String>,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct CombatData {
    /// Skeleton asset name → `StringPool.Get(bone GameObject name)` → bone (`FindBone`'s map).
    pub skeletons: HashMap<String, HashMap<u32, Bone>>,
    /// `ArmorProperties.area` by asset name.
    pub armor: HashMap<String, i32>,
    pub damage: HashMap<String, DamageProps>,
    pub directions: HashMap<u32, Vec<DirectionProp>>,
    pub weakpoints: HashMap<u32, Vec<Weakpoint>>,
    /// Explosive physics by prefab id: `explosives.json` beside the combat file (`weapons::data`).
    pub explosives: HashMap<u32, crate::weapons::data::BodyDef>,
    /// Corpse runtime colliders by prefab id: `corpses.json` beside the combat file.
    pub corpses: HashMap<u32, super::corpse_box::CorpseBox>,
    /// The layer collision matrix (`truth::layers`): `from_config` fails without it.
    pub layers: Option<crate::truth::layers::Matrix>,
}

#[derive(Deserialize)]
struct RawBone {
    bone: Option<String>,
    #[serde(rename = "boneName")]
    bone_name: Option<String>,
    area: Option<i32>,
}

#[derive(Deserialize)]
struct RawSkeleton {
    name: String,
    bones: Vec<RawBone>,
}

#[derive(Deserialize)]
struct Named<T> {
    name: String,
    #[serde(flatten)]
    rest: T,
}

#[derive(Deserialize)]
struct RawArmor {
    area: Option<i32>,
}

#[derive(Deserialize)]
struct RawDamage {
    fallback: String,
    bones: Vec<RawDamageBone>,
}

#[derive(Deserialize)]
struct RawDamageBone {
    area: Option<i32>,
    damage: Option<f32>,
}

#[derive(Deserialize)]
struct RawPose {
    pos: [f32; 3],
    rot: [f32; 4],
}

#[derive(Deserialize)]
struct RawDirection {
    #[serde(flatten)]
    pose: RawPose,
    center: [Option<f32>; 3],
    extents: [Option<f32>; 3],
    #[serde(rename = "extraProtection")]
    extra_protection: String,
}

#[derive(Deserialize)]
struct RawWeakpoint {
    #[serde(flatten)]
    pose: RawPose,
    #[serde(rename = "blockWhenRoofAttached")]
    block_when_roof_attached: bool,
}

#[derive(Deserialize)]
struct RawPrefab {
    #[serde(rename = "prefabID")]
    prefab_id: u32,
    directions: Vec<RawDirection>,
    weakpoints: Vec<RawWeakpoint>,
}

#[derive(Deserialize)]
struct Raw {
    skeletons: Vec<RawSkeleton>,
    armor: Vec<Named<RawArmor>>,
    #[serde(rename = "damageProperties")]
    damage: Vec<Named<RawDamage>>,
    prefabs: Vec<RawPrefab>,
}

fn v3(a: [Option<f32>; 3]) -> Vec3 {
    rsf_physics::v3(
        a[0].unwrap_or(0.0),
        a[1].unwrap_or(0.0),
        a[2].unwrap_or(0.0),
    )
}

/// `rsf.combat`: the file, or empty data (with a warning) when the default was never baked.
pub fn from_config(
    cfg: &crate::config::ServerConfig,
    pool: &StringPool,
) -> Result<CombatData, Error> {
    let layers = Some(crate::truth::layers::load(&cfg.truth)?);
    let Some(path) = cfg.combat.as_deref() else {
        return Ok(CombatData { layers, ..CombatData::default() });
    };
    if !path.exists() && path == Path::new(crate::config::DEFAULT_COMBAT) {
        tracing::warn!(
            "combat: {} missing (placebake --combat-out) — hits carry no bone areas",
            path.display()
        );
        return Ok(CombatData { layers, ..CombatData::default() });
    }
    let mut data = CombatData { layers, ..CombatData::load(path, pool)? };
    let explosives = path.with_file_name("explosives.json");
    if let Ok(text) = std::fs::read_to_string(&explosives) {
        data.explosives = crate::weapons::data::parse(&text)
            .map_err(|e| format!("{}: {e}", explosives.display()))?;
    }
    let corpses = path.with_file_name("corpses.json");
    if let Ok(text) = std::fs::read_to_string(&corpses) {
        data.corpses = super::corpse_box::parse(&text).map_err(|e| format!("{}: {e}", corpses.display()))?;
    }
    tracing::info!(
        "combat {}: {} skeletons",
        path.display(),
        data.skeletons.len()
    );
    Ok(data)
}

impl CombatData {
    pub fn load(path: &Path, pool: &StringPool) -> Result<Self, Error> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_json(&text, pool).map_err(|e| format!("{}: {e}", path.display()).into())
    }

    /// port: SkeletonProperties.BuildDictionary — the first bone of a name wins.
    #[crate::probe::hit]
    pub fn from_json(json: &str, pool: &StringPool) -> Result<Self, String> {
        let raw: Raw = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut out = Self::default();
        for s in raw.skeletons {
            let mut bones = HashMap::new();
            for b in s.bones {
                let Some(go) = b.bone else { continue };
                bones.entry(pool.get(&go)).or_insert(Bone {
                    name: b.bone_name.unwrap_or_default(),
                    area: b.area.unwrap_or(0),
                });
            }
            out.skeletons.insert(s.name, bones);
        }
        for a in raw.armor {
            out.armor.insert(a.name, a.rest.area.unwrap_or(0));
        }
        for d in raw.damage {
            let bones = d.rest.bones.iter();
            out.damage.insert(
                d.name,
                DamageProps {
                    bones: bones
                        .map(|b| (b.area.unwrap_or(0), b.damage.unwrap_or(1.0)))
                        .collect(),
                    fallback: Some(d.rest.fallback).filter(|f| !f.is_empty()),
                },
            );
        }
        for p in raw.prefabs {
            let pose = |r: &RawPose| {
                let [x, y, z, w] = r.rot;
                (
                    rsf_physics::v3(r.pos[0], r.pos[1], r.pos[2]),
                    Quat { x, y, z, w },
                )
            };
            let dirs = p.directions.iter().map(|d| {
                let (position, rotation) = pose(&d.pose);
                DirectionProp {
                    position,
                    rotation,
                    center: v3(d.center),
                    extents: v3(d.extents),
                    extra_protection: d.extra_protection.clone(),
                }
            });
            out.directions.insert(p.prefab_id, dirs.collect());
            let weak = p.weakpoints.iter().map(|w| Weakpoint {
                position: pose(&w.pose).0,
                block_when_roof_attached: w.block_when_roof_attached,
            });
            out.weakpoints.insert(p.prefab_id, weak.collect());
        }
        Ok(out)
    }

    /// port: DamageProperties.GetMultiplier — the first entry of that area, else the fallback's,
    /// else 1.
    #[crate::probe::hit]
    pub fn multiplier(&self, props: &str, area: i32) -> f32 {
        let mut at = self.damage.get(props);
        while let Some(p) = at {
            if let Some(&(_, m)) = p.bones.iter().find(|(a, _)| *a == area) {
                return m;
            }
            at = p.fallback.as_deref().and_then(|f| self.damage.get(f));
        }
        1.0
    }
}
