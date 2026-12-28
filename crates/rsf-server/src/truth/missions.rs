//! missions.json (tools/truth `MissionDump`): the mission manifest's missions with the inputs of
//! `BaseMission.Server_UpdateMissionValidState`, each mission provider prefab's missions, and the
//! server's mission convar and game mode.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::Resource;
use serde_json::Value;

use super::Prefabs;
use super::mission_objectives::{self as objectives, EntityDef, ObjectiveDef};
use super::mission_rewards::Reward;
use super::position_generators::{self, PositionGenerator, WorldGeneratorDef};
use crate::Error;
use crate::notify::mission_instance_port::MissionStatus;

/// `MissionObjective` types whose `IsObjectiveValid` is not the base one (it needs the world).
const WORLD_OBJECTIVES: [&str; 5] = [
    "MissionObjective_GoToDeepSea",
    "MissionObjective_GoToDeepSeaIsland",
    "MissionObjective_GoToFloatingCity",
    "MissionObjective_KillEntityInDeepSea",
    "MissionObjective_MetalDetectorDeepSeaTreasure",
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MissionDef {
    pub required_tags: Vec<String>,
    /// `positionGenerators`: each one samples the world (`notify::mission_positions`).
    pub generators: Vec<PositionGenerator>,
    /// An objective's `IsObjectiveValid` reads the world.
    pub world_objectives: bool,
    pub shortname: String,
    pub objectives: Vec<ObjectiveDef>,
    pub entities: Vec<EntityDef>,
    /// `prerequisiteMissions`: the mission and the status it must have.
    pub prerequisites: Vec<(u32, MissionStatus)>,
    pub repeat_success: i32,
    pub repeat_failed: i32,
    pub time_limit: i32,
    /// `completeSilently`.
    pub silent: bool,
    pub accept_effect: String,
    pub failed_effect: String,
    pub victory_effect: String,
    /// `missionName.english`.
    pub name: String,
    /// `GetRewardChoices()`.
    pub rewards: Vec<Vec<Reward>>,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct MissionData {
    pub missions: HashMap<u32, Arc<MissionDef>>,
    /// Provider prefab id → `GetAllMissions()` ids, in order.
    pub providers: HashMap<u32, Vec<u32>>,
    /// `basemission.missionsenabled`.
    pub enabled: bool,
    /// The active game mode's tags and blocked mission ids.
    pub mode: Option<(Vec<String>, Vec<u32>)>,
    /// positiongenerators.json's assets by name; empty with an older dump.
    pub world_generators: HashMap<String, WorldGeneratorDef>,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

fn ids(v: Option<&Value>) -> Vec<u32> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).map(|u| u as u32).collect()
}

fn whole(m: &Value, k: &str) -> i32 {
    m.get(k).and_then(Value::as_i64).and_then(|n| i32::try_from(n).ok()).unwrap_or_default()
}

/// `prerequisiteMissions` (`BaseMission:<asset name>`); an unset mission has id 0, which none has.
fn prerequisites(all: &Value, m: &Value) -> Vec<(u32, MissionStatus)> {
    let id_of = |name: &str| {
        let all = all.get("missions")?.as_array()?;
        all.iter().find(|o| o.get("$name").and_then(Value::as_str) == Some(name))?.get("$id")?.as_u64()
    };
    let rows = m.get("prerequisiteMissions").and_then(Value::as_array);
    rows.into_iter()
        .flatten()
        .map(|p| {
            let name = objectives::text(p, "mission");
            let status = MissionStatus::from_name(&objectives::text(p, "desiredStatus"));
            (name.split_once(':').and_then(|(_, n)| id_of(n)).unwrap_or_default() as u32, status)
        })
        .collect()
}

impl MissionData {
    /// port: MissionManifest.GetFromShortName
    #[crate::probe::hit]
    pub fn by_shortname(&self, shortname: &str) -> Option<u32> {
        self.missions.iter().find(|(_, d)| d.shortname == shortname).map(|(&id, _)| id)
    }

    pub fn from_json(json: &str, prefabs: &Prefabs) -> Result<Self, Error> {
        let v: Value = serde_json::from_str(json).map_err(|e| format!("missions.json: {e}"))?;
        let missions = v
            .get("missions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|m| Some((m.get("$id")?.as_u64()? as u32, m)))
            .map(|(id, m)| {
                let world_objectives = m.get("$objectives").and_then(Value::as_array).into_iter().flatten().any(|o| {
                    o.get("$type").and_then(Value::as_str).is_some_and(|t| WORLD_OBJECTIVES.contains(&t))
                });
                let def = MissionDef {
                    required_tags: strings(m.get("requiredGameModeTags")),
                    generators: position_generators::of_mission(m)?,
                    world_objectives,
                    shortname: objectives::text(m, "shortname"),
                    objectives: objectives::objectives(m),
                    entities: objectives::entities(m),
                    prerequisites: prerequisites(&v, m),
                    repeat_success: whole(m, "repeatDelaySecondsSuccess"),
                    repeat_failed: whole(m, "repeatDelaySecondsFailed"),
                    time_limit: whole(m, "timeLimitSeconds"),
                    silent: objectives::flag(m, "completeSilently"),
                    accept_effect: objectives::text(m, "acceptEffect"),
                    failed_effect: objectives::text(m, "failedEffect"),
                    victory_effect: objectives::text(m, "victoryEffect"),
                    name: objectives::text(m, "missionName"),
                    rewards: super::mission_rewards::choices(m),
                };
                Ok((id, Arc::new(def)))
            })
            .collect::<Result<_, Error>>()?;
        let providers = v
            .get("providers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            // `Server_StartMissionValidStateWorkQueue` skips the tutorial's provider.
            .filter(|p| p.get("type").and_then(Value::as_str) != Some("TutorialNPC"))
            .filter_map(|p| Some((prefabs.id_of(p.get("prefab")?.as_str()?)?, ids(p.get("missions")))))
            .collect();
        let mode = v.get("gameMode").filter(|m| m.is_object()).map(|m| (strings(m.get("tags")), ids(m.get("blockedMissions"))));
        let enabled = v.get("missionsenabled").and_then(Value::as_bool).unwrap_or(true);
        Ok(Self { missions, providers, enabled, mode, world_generators: HashMap::new() })
    }

    /// port: BaseMission.Server_UpdateMissionValidState as far as it needs no world — `None` when
    /// a position generator or a world objective decides (the caller falls back to the pins).
    #[crate::probe::hit]
    pub fn validity(&self, mission: u32) -> Option<bool> {
        let m = self.missions.get(&mission)?;
        if !self.enabled {
            return Some(false);
        }
        if let Some((tags, blocked)) = &self.mode
            && (blocked.contains(&mission) || (!m.required_tags.is_empty() && !m.required_tags.iter().any(|t| tags.contains(t))))
        {
            return Some(false);
        }
        (m.generators.is_empty() && !m.world_objectives).then_some(true)
    }
}
