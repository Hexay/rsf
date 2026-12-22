//! `BaseMission.positionGenerators` (missions.json) and the `WorldPositionGenerator` assets they
//! name (positiongenerators.json, tools/truth `MissionDump`; optional: an older dump lacks it).

use std::collections::HashMap;

use serde_json::Value;

use super::spawns::filter_from_json;
use crate::Error;
use crate::spawn::SpawnFilter;

pub const FILE: &str = "positiongenerators.json";

/// `PositionGenerator.RelativeType` with `centerOnPositionIdentifier`.
#[derive(Debug, Clone, PartialEq)]
pub enum RelativeTo {
    Provider,
    Position(String),
    /// `Player`: `TryGetRelativeToPosition` fails.
    Player,
}

/// `PositionGenerator.PositionType` with the fields it reads.
#[derive(Debug, Clone, PartialEq)]
pub enum PositionType {
    MissionPoint { flags: i32, exclusion_flags: i32 },
    /// The asset's name.
    World(String),
    /// `sqrMinimumDistanceToMissionPoint` of the mission's `LabsBoomboxBonus` objective.
    LabWithBoomboxes { sqr_min_distance: f32 },
    /// Not ported (`DungeonPoint`, `Radius`, `UnderwaterLab`).
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PositionGenerator {
    pub identifier: String,
    pub min_dist: f32,
    pub max_dist: f32,
    pub allow_double: bool,
    pub exclusive: bool,
    pub relative_to: RelativeTo,
    pub kind: PositionType,
}

/// A `WorldPositionGenerator` asset.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldGeneratorDef {
    pub filter: SpawnFilter,
    pub cutoff: f32,
    pub above_water: bool,
    pub max_slope_radius: f32,
    pub max_slope_degrees: f32,
    pub check_sphere_radius: f32,
    pub check_sphere_mask: i32,
}

fn float(v: &Value, k: &str) -> f32 {
    match v.get(k) {
        Some(Value::String(s)) => s.parse().unwrap_or(0.0),
        Some(x) => x.as_f64().unwrap_or(0.0) as f32,
        None => 0.0,
    }
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// `MissionPoint.MissionPointEnum` as the dump writes it: a number, or names.
fn point_flags(v: &Value, k: &str) -> Result<i32, Error> {
    let s = text(v, k);
    if let Ok(n) = s.parse() {
        return Ok(n);
    }
    s.split(", ").try_fold(0, |acc, name| {
        Ok(acc
            | match name {
                "EasyMonument" => 1,
                "MediumMonument" => 2,
                "HardMonument" => 4,
                "Item_Hidespot" => 8,
                "Underwater" => 0x80,
                "Tutorial_Bear" => 0x100,
                "AtmosphereSensor" => 0x200,
                "SafeZoneMonument" => 0x400,
                "OilRigMonument" => 0x800,
                "OilRigCCTVRoom" => 0x1000,
                "FloatingCity" => 0x2000,
                _ => return Err(format!("missions.json: unknown MissionPointEnum {name:?}").into()),
            })
    })
}

/// A mission's `positionGenerators`, in order.
pub fn of_mission(mission: &Value) -> Result<Vec<PositionGenerator>, Error> {
    let list = mission.get("positionGenerators").and_then(Value::as_array).into_iter().flatten();
    list.map(|g| {
        let kind = match text(g, "positionType") {
            "MissionPoint" => PositionType::MissionPoint { flags: point_flags(g, "Flags")?, exclusion_flags: point_flags(g, "ExclusionFlags")? },
            "WorldPositionGenerator" => PositionType::World(text(g, "worldPositionGenerator").trim_start_matches("WorldPositionGenerator:").to_owned()),
            "UnderwaterLabWithBoomboxes" => lab_with_boomboxes(mission),
            _ => PositionType::Other,
        };
        let relative_to = match text(g, "relativeTo") {
            "Provider" => RelativeTo::Provider,
            "Position" => RelativeTo::Position(text(g, "centerOnPositionIdentifier").to_owned()),
            _ => RelativeTo::Player,
        };
        let flag = |k: &str| g.get(k).and_then(Value::as_bool).unwrap_or(false);
        Ok(PositionGenerator {
            identifier: text(g, "identifier").to_owned(),
            min_dist: float(g, "minDistForMovePoint"),
            max_dist: float(g, "maxDistForMovePoint"),
            allow_double: flag("allowDoubleDistanceIfNoOptionsAreFound"),
            exclusive: flag("positionsAreExclusive"),
            relative_to,
            kind,
        })
    })
    .collect()
}

/// The first `MissionObjective_UnderwaterLabsBoomboxBonus`' radius. `Other` for one without
/// `requireProximityToPosition` (no mission of 26139947).
fn lab_with_boomboxes(mission: &Value) -> PositionType {
    let bonus = mission.get("$objectives").and_then(Value::as_array).into_iter().flatten().find(|o| text(o, "$type") == "MissionObjective_UnderwaterLabsBoomboxBonus");
    match bonus {
        Some(o) if !text(o, "requireProximityToPosition").trim().is_empty() => {
            let d = float(o, "minimumDistanceToMissionPoint");
            PositionType::LabWithBoomboxes { sqr_min_distance: d * d }
        }
        _ => PositionType::Other,
    }
}

/// positiongenerators.json: the assets by name.
pub fn assets(json: &str) -> Result<HashMap<String, WorldGeneratorDef>, Error> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("{FILE}: {e}"))?;
    let list = v.get("generators").and_then(Value::as_array).into_iter().flatten();
    list.map(|g| {
        let def = WorldGeneratorDef {
            filter: filter_from_json(g.get("Filter").unwrap_or(&Value::Null))?,
            cutoff: float(g, "FilterCutoff"),
            above_water: g.get("aboveWater").and_then(Value::as_bool).unwrap_or(false),
            max_slope_radius: float(g, "MaxSlopeRadius"),
            max_slope_degrees: float(g, "MaxSlopeDegrees"),
            check_sphere_radius: float(g, "CheckSphereRadius"),
            check_sphere_mask: g.get("CheckSphereMask").and_then(Value::as_i64).unwrap_or(0) as i32,
        };
        Ok((text(g, "$name").to_owned(), def))
    })
    .collect()
}
