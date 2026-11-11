//! missions.json (tools/truth `MissionDump`): the mission manifest's missions with the inputs of
//! `BaseMission.Server_UpdateMissionValidState`, each mission provider prefab's missions, and the
//! server's mission convar and game mode.

use std::collections::HashMap;

use bevy_ecs::prelude::Resource;
use serde_json::Value;

use super::Prefabs;
use crate::Error;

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
    /// `positionGenerators.Length`: each one samples the world (mission points, topology).
    pub position_generators: usize,
    /// An objective's `IsObjectiveValid` reads the world.
    pub world_objectives: bool,
}

#[derive(Resource, Debug, Clone, Default)]
pub struct MissionData {
    pub missions: HashMap<u32, MissionDef>,
    /// Provider prefab id → `GetAllMissions()` ids, in order.
    pub providers: HashMap<u32, Vec<u32>>,
    /// `basemission.missionsenabled`.
    pub enabled: bool,
    /// The active game mode's tags and blocked mission ids.
    pub mode: Option<(Vec<String>, Vec<u32>)>,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

fn ids(v: Option<&Value>) -> Vec<u32> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).map(|u| u as u32).collect()
}

impl MissionData {
    pub fn from_json(json: &str, prefabs: &Prefabs) -> Result<Self, Error> {
        let v: Value = serde_json::from_str(json).map_err(|e| format!("missions.json: {e}"))?;
        let missions = v
            .get("missions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let id = m.get("$id")?.as_u64()? as u32;
                let world_objectives = m.get("$objectives").and_then(Value::as_array).into_iter().flatten().any(|o| {
                    o.get("$type").and_then(Value::as_str).is_some_and(|t| WORLD_OBJECTIVES.contains(&t))
                });
                let def = MissionDef {
                    required_tags: strings(m.get("requiredGameModeTags")),
                    position_generators: m.get("positionGenerators").and_then(Value::as_array).map_or(0, Vec::len),
                    world_objectives,
                };
                Some((id, def))
            })
            .collect();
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
        Ok(Self { missions, providers, enabled, mode })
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
        (m.position_generators == 0 && !m.world_objectives).then_some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validity_is_computed_only_without_the_world() {
        let json = r#"{"missionsenabled": true, "gameMode": {"tags": ["missions-enabled"], "blockedMissions": [3]},
            "missions": [
              {"$id": 1, "requiredGameModeTags": [], "positionGenerators": [], "$objectives": [{"$type": "MissionObjective_Harvest"}]},
              {"$id": 2, "requiredGameModeTags": [], "positionGenerators": [{}], "$objectives": []},
              {"$id": 3, "requiredGameModeTags": [], "positionGenerators": [], "$objectives": []},
              {"$id": 4, "requiredGameModeTags": ["pve"], "positionGenerators": [], "$objectives": []},
              {"$id": 5, "requiredGameModeTags": [], "positionGenerators": [], "$objectives": [{"$type": "MissionObjective_GoToDeepSea"}]}
            ], "providers": []}"#;
        let d = MissionData::from_json(json, &Prefabs::default()).unwrap();
        assert_eq!([1, 2, 3, 4, 5, 6].map(|m| d.validity(m)), [Some(true), None, Some(false), Some(false), None, None]);
        let off = MissionData { enabled: false, ..d };
        assert_eq!(off.validity(1), Some(false));
    }
}
