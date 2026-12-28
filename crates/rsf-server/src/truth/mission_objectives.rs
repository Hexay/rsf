//! missions.json's objectives (`BaseMission.objectives`, each with its `MissionObjective` asset) and
//! `spawnMissionEntityDefinitions`.

use serde_json::Value;

use super::mission_rewards::Reward;

/// The objective types whose behaviour ours ports, with the asset's fields.
#[derive(Debug, Clone, PartialEq)]
pub enum ObjectiveKind {
    Move { position: String, dist: f32, reset_dist: f32, can_reset: bool, use_2d: bool, mountable: bool },
    AcquireItem { item: String, amount: i32, allow_stack: bool, accept_existing: bool, position: String, can_reset: bool },
    SpeakWith { return_items: Vec<(String, f32)>, destroy: bool },
    /// TODO(exact): a type not ported never progresses.
    Other(String),
}

/// `BaseMission.MissionObjectiveEntry`.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectiveDef {
    pub kind: ObjectiveKind,
    pub required: bool,
    pub only_if_started: bool,
    pub after_prior: bool,
    pub after: Vec<usize>,
    pub auto_complete: Vec<usize>,
    pub required_entities: Vec<String>,
    /// Each with `isIncremental`.
    pub bonus_rewards: Vec<(Reward, bool)>,
}

/// `BaseMission.MissionEntityEntry`.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityDef {
    pub identifier: String,
    pub prefab: String,
    pub on_start: bool,
    pub position: String,
    pub cleanup_success: bool,
    pub cleanup_failed: bool,
    /// `overrideLootOnItem` is set.
    pub override_loot: bool,
}

pub(super) fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or_default()
}

pub(super) fn text(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned()
}

pub(super) fn number(v: &Value, k: &str) -> f32 {
    v.get(k).and_then(Value::as_f64).unwrap_or_default() as f32
}

pub(super) fn rows<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v.get(k).and_then(Value::as_array).into_iter().flatten()
}

fn indices(v: &Value, k: &str) -> Vec<usize> {
    rows(v, k).filter_map(Value::as_u64).filter_map(|i| usize::try_from(i).ok()).collect()
}

/// `item:<shortname>`.
fn item(v: &Value, k: &str) -> String {
    text(v, k).trim_start_matches("item:").to_owned()
}

fn kind(o: &Value) -> ObjectiveKind {
    match o.get("$type").and_then(Value::as_str).unwrap_or_default() {
        "MissionObjective_Move" => ObjectiveKind::Move {
            position: text(o, "positionName"),
            dist: number(o, "distForCompletion"),
            reset_dist: number(o, "distanceForReset"),
            can_reset: flag(o, "canBeReset"),
            use_2d: flag(o, "use2DDistance"),
            mountable: o.get("requiredMountable").is_some_and(|m| !m.is_null()),
        },
        "MissionObjective_AcquireItem" => ObjectiveKind::AcquireItem {
            item: item(o, "targetItem"),
            amount: o.get("targetItemAmount").and_then(Value::as_i64).and_then(|a| i32::try_from(a).ok()).unwrap_or_default(),
            allow_stack: flag(o, "allowStackEvents"),
            accept_existing: flag(o, "acceptExistingItems"),
            position: text(o, "position"),
            can_reset: flag(o, "canBeReset"),
        },
        "MissionObjective_SpeakWith" => ObjectiveKind::SpeakWith {
            return_items: rows(o, "requiredReturnItems").map(|r| (item(r, "itemDef"), number(r, "amount"))).collect(),
            destroy: flag(o, "destroyReturnItems"),
        },
        other => ObjectiveKind::Other(other.to_owned()),
    }
}

/// The entries, each with its asset (`$objectives` runs parallel to `objectives`).
pub(super) fn objectives(m: &Value) -> Vec<ObjectiveDef> {
    rows(m, "objectives")
        .zip(rows(m, "$objectives"))
        .map(|(e, asset)| ObjectiveDef {
            kind: kind(asset),
            required: flag(e, "isRequired"),
            only_if_started: flag(e, "onlyProgressIfStarted"),
            after_prior: flag(e, "startAfterPriorObjectives"),
            after: indices(e, "startAfterCompletedObjectives"),
            auto_complete: indices(e, "autoCompleteOtherObjectives"),
            required_entities: rows(e, "requiredEntities").filter_map(Value::as_str).map(str::to_owned).collect(),
            bonus_rewards: super::mission_rewards::bonus(e),
        })
        .collect()
}

pub(super) fn entities(m: &Value) -> Vec<EntityDef> {
    rows(m, "spawnMissionEntityDefinitions")
        .map(|e| EntityDef {
            identifier: text(e, "identifier"),
            prefab: text(e, "entityRef"),
            on_start: flag(e, "spawnOnMissionStart"),
            position: text(e, "spawnPositionToUse"),
            cleanup_success: flag(e, "cleanupOnMissionSuccess"),
            cleanup_failed: flag(e, "cleanupOnMissionFailed"),
            override_loot: rows(e, "overrideLootOnItem").next().is_some(),
        })
        .collect()
}
