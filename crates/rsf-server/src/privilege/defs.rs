//! The `Decay` and `Upkeep` PrefabAttributes per prefab, from the truth dump's decay.json.

use std::collections::HashMap;

use bevy_ecs::prelude::Resource;
use serde_json::Value;

use super::convars::UpkeepConvars;
use crate::building::defs::grade;

const HOURS: f32 = 3600.0;

/// A `Decay` subclass with its fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DecayKind {
    /// `BuildingBlockDecay`: the block's grade; `isFoundation` from the prefab name.
    BuildingBlock { is_foundation: bool },
    /// `BuildingGradeDecay.decayGrade`.
    BuildingGrade(i32),
    /// `DeployableDecay` (hours; `healRate` only with `overrideHealRate`).
    Deployable {
        delay: f32,
        duration: f32,
        tick_override: f32,
        decay_indoors: bool,
        heal_rate: Option<f32>,
    },
}

/// `Upkeep`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Upkeep {
    pub multiplier: f32,
    pub high_wall: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecayDef {
    /// `PrefabAttribute.server.Find<Decay>` (the first); `None` for the unported subclasses
    /// (`SprayDecay`, `BoatBuildingBlockDecay`), which then never decay.
    pub decay: Option<DecayKind>,
    pub upkeep: Option<Upkeep>,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct DecayDefs(pub HashMap<u32, DecayDef>);

impl DecayDefs {
    pub fn get(&self, prefab: u32) -> Option<&DecayDef> {
        self.0.get(&prefab)
    }

    /// decay.json; prefab paths resolve through the string pool (`lowercase path → id`).
    pub fn from_json(json: &str, pool: &crate::truth::StringPool) -> Result<Self, crate::Error> {
        let raw: Vec<Value> = serde_json::from_str(json).map_err(|e| format!("decay.json: {e}"))?;
        let mut out = HashMap::new();
        for r in raw {
            let Some(path) = r["prefab"].as_str() else {
                continue;
            };
            let id = pool.get(path);
            if id == 0 {
                continue;
            }
            let decay = r["decay"]
                .as_array()
                .and_then(|a| a.first())
                .and_then(|d| kind(d, path));
            let upkeep = r["upkeep"].as_object().map(|u| Upkeep {
                multiplier: u["upkeepMultiplier"].as_f64().unwrap_or(1.0) as f32,
                high_wall: u["highWall"].as_bool().unwrap_or(false),
            });
            out.insert(id, DecayDef { decay, upkeep });
        }
        Ok(Self(out))
    }
}

fn kind(d: &Value, path: &str) -> Option<DecayKind> {
    let f = |k: &str, def: f32| d[k].as_f64().map_or(def, |v| v as f32);
    match d["$type"].as_str()? {
        "BuildingBlockDecay" => {
            let name = path.to_ascii_lowercase();
            Some(DecayKind::BuildingBlock {
                is_foundation: name.contains("foundation") || name.contains("hull"),
            })
        }
        "BuildingGradeDecay" => Some(DecayKind::BuildingGrade(grade::from_name(
            d["decayGrade"].as_str().unwrap_or("Twigs"),
        ))),
        "DeployableDecay" => Some(DecayKind::Deployable {
            delay: f("decayDelay", 8.0),
            duration: f("decayDuration", 8.0),
            tick_override: f("decayTickOverride", 0.0),
            decay_indoors: d["decayIndoors"].as_bool().unwrap_or(false),
            heal_rate: d["overrideHealRate"]
                .as_bool()
                .unwrap_or(false)
                .then(|| f("healRate", 1.0)),
        }),
        _ => None,
    }
}

/// port: Decay.GetDecayDelay(BuildingGrade.Enum)
#[crate::probe::hit]
pub fn grade_delay(cv: &UpkeepConvars, g: i32) -> f32 {
    if cv.upkeep {
        if cv.delay_override > 0.0 {
            return cv.delay_override;
        }
        return cv.delay[grade_index(g)] * HOURS;
    }
    match g {
        grade::WOOD | grade::STONE | grade::METAL => 64800.0,
        grade::TOP_TIER => 86400.0,
        _ => 3600.0,
    }
}

/// port: Decay.GetDecayDuration(BuildingGrade.Enum)
#[crate::probe::hit]
pub fn grade_duration(cv: &UpkeepConvars, g: i32) -> f32 {
    if cv.upkeep {
        if cv.duration_override > 0.0 {
            return cv.duration_override;
        }
        return cv.duration[grade_index(g)] * HOURS;
    }
    match g {
        grade::WOOD => 86400.0,
        grade::STONE => 172_800.0,
        grade::METAL => 259_200.0,
        grade::TOP_TIER => 432_000.0,
        _ => 3600.0,
    }
}

/// The `switch` default is twigs.
fn grade_index(g: i32) -> usize {
    match g {
        grade::WOOD => 1,
        grade::STONE => 2,
        grade::METAL => 3,
        grade::TOP_TIER => 4,
        _ => 0,
    }
}

impl DecayKind {
    /// port: Decay.GetDecayDelay(BaseEntity) — `grade` is the block's (`Twigs` for a non-block).
    #[crate::probe::hit]
    pub fn delay(&self, cv: &UpkeepConvars, block_grade: Option<i32>) -> f32 {
        match *self {
            Self::BuildingBlock { .. } => grade_delay(cv, block_grade.unwrap_or(grade::TWIGS)),
            Self::BuildingGrade(g) => grade_delay(cv, g),
            Self::Deployable { delay, .. } => delay * 60.0 * 60.0,
        }
    }

    /// port: Decay.GetDecayDuration(BaseEntity)
    #[crate::probe::hit]
    pub fn duration(&self, cv: &UpkeepConvars, block_grade: Option<i32>) -> f32 {
        match *self {
            Self::BuildingBlock { .. } => grade_duration(cv, block_grade.unwrap_or(grade::TWIGS)),
            Self::BuildingGrade(g) => grade_duration(cv, g),
            Self::Deployable { duration, .. } => duration * 60.0 * 60.0,
        }
    }

    /// port: Decay.GetHealScale
    /// port: DeployableDecay.GetHealScale
    #[crate::probe::hit]
    pub fn heal_scale(&self, cv: &UpkeepConvars) -> f32 {
        match *self {
            Self::Deployable {
                heal_rate: Some(r), ..
            } => r,
            _ => cv.upkeep_heal_scale,
        }
    }

    /// port: Decay.GetDecayTickOverride
    /// port: DeployableDecay.GetDecayTickOverride
    #[crate::probe::hit]
    pub fn tick_override(&self) -> f32 {
        match *self {
            Self::Deployable { tick_override, .. } => tick_override,
            _ => 0.0,
        }
    }
}
