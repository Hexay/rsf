//! One NPC prefab's brain and navigator from truth `npcs.json` (`tools/truth/src/NpcDump.cs`):
//! the design filenames, `AIBrainSenses.Init`'s arguments, the states' navigator tuning and the
//! SetDestination fields. Engine-free; the server's loader reads the file.

use serde_json::Value;

use crate::nav::{NavParams, Speed};
use crate::navigator::{NavConvars, Navigator};
use crate::senses::{OwnerKind, Params};

#[derive(Debug, Clone, PartialEq)]
pub struct NpcPrefab {
    pub path: String,
    pub prefab_id: u32,
    /// The entity's class (`ScientistNPC`, `ScarecrowNPC`, …) and its brain's.
    pub ty: String,
    pub brain_type: String,
    pub designs: Vec<String>,
    pub senses: Params,
    pub nav: NavParams,
    pub navigator: Navigator,
    /// The Gen2 `RustNavMeshAgent` the navigator drives.
    pub agent: Option<rsf_ai::agent::Params>,
    pub can_be_blinded: bool,
    /// `BaseAIBrain.AllowedToSleep`.
    pub allowed_to_sleep: bool,
    pub heal_below: f32,
    pub heal_chance: f32,
    /// `BaseAIBrain.AttackRangeMultiplier` (`EngagementRange`).
    pub attack_range_multiplier: f32,
    pub movement_tick_start_delay: f32,
    /// `BaseNavigator.Speed` (UpdateSpeed: `Agent.speed = Speed · fraction`).
    pub speed: f32,
    /// `BaseNavigator.Acceleration` / `TurnSpeed`, written to the agent by `Init`.
    pub acceleration: f32,
    pub turn_speed: f32,
}

/// `RustNavMeshAgent`'s serialized fields as NpcDump writes them, `settings` = its
/// `NavMesh.GetSettingsByID` (`agentTypeRadius`).
fn agent(a: &Value, settings: Option<&Value>) -> Option<rsf_ai::agent::Params> {
    let f = |k: &str| a.get(k).and_then(|v| v.get("defaultValue").or(Some(v))).and_then(Value::as_f64).map(|x| x as f32);
    const GAITS: [&str; 6] = ["Sneak", "Walk", "Jog", "Run", "Sprint", "FullSprint"];
    let gait = a.get("minimumGait").and_then(Value::as_str).and_then(|g| GAITS.iter().position(|x| *x == g)).unwrap_or(0) as i32;
    Some(rsf_ai::agent::Params {
        speeds: [f("sneakSpeed")?, f("walkSpeed")?, f("jogSpeed")?, f("runSpeed")?, f("sprintSpeed")?, f("fullSprintSpeed")?],
        acceleration: f("_acceleration")?,
        deceleration: f("deceleration")?,
        emergency_deceleration: f("emergencyDeceleration")?,
        angular_speed: f("_angularSpeed")?,
        max_turn_radius: f("maxTurnRadius")?,
        base_offset: f("_baseOffset")?,
        desired_speed: f("_desiredSpeed").unwrap_or(0.0),
        can_steer: flag(a, "canSteer"),
        let_unity_move: flag(a, "letUnityMoveAgentIfPossible"),
        // older truth lacks agentSettings: vanilla's values (Humanoid 0 → 0.25, -1372625422 → 0.5)
        agent_type_radius: match settings.and_then(|s| s.get("agentRadius")).and_then(Value::as_f64) {
            Some(r) if r > 0.0 => r as f32,
            Some(_) => 0.5,
            None if a.get("_agentTypeID").and_then(Value::as_i64) == Some(0) => 0.25,
            None => 0.5,
        },
        can_swim: flag(a, "canSwim"),
        can_open_doors: flag(a, "canOpenDoors"),
        minimum_gait: gait,
        stopping_distance: f("_stoppingDistance")?,
        update_position: flag(a, "_updatePosition"),
        update_rotation: flag(a, "_updateRotation"),
        npc_doors_open_for_entity: flag(a, "npcDoorsOpenForEntity"),
        desired_swim_depth: f("desiredSwimDepth").unwrap_or(0.7),
        swim_speed: f("swimSpeed").unwrap_or(0.6),
        swim_sprint_speed: f("swimSprintSpeed").unwrap_or(0.89),
    })
}

fn num(v: &Value, k: &str, d: f32) -> f32 {
    v.get(k).and_then(Value::as_f64).map_or(d, |x| x as f32)
}

fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

/// `EntityType` as `Enum.ToString()` wrote it: a number, a name, or `A, B` for combined flags.
fn sense_types(v: Option<&Value>) -> i32 {
    const NAMES: [(&str, i32); 7] = [
        ("Player", 1), ("NPC", 2), ("WorldItem", 4), ("Corpse", 8), ("TimedExplosive", 0x10), ("Chair", 0x20), ("BasePlayerNPC", 0x40),
    ];
    match v {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) as i32,
        Some(Value::String(s)) => s.parse().unwrap_or_else(|_| {
            s.split(',').map(str::trim).filter_map(|n| NAMES.iter().find(|x| x.0 == n)).map(|x| x.1).fold(0, |a, b| a | b)
        }),
        _ => 0,
    }
}

fn speed(v: Option<&Value>) -> Speed {
    match v.and_then(Value::as_str) {
        Some("Slowest") => Speed::Slowest,
        Some("Slow") => Speed::Slow,
        Some("Fast") => Speed::Fast,
        _ => Speed::Normal,
    }
}

/// A `prefabs[]` record.
pub fn parse(rec: &Value) -> Option<NpcPrefab> {
    let b = rec.get("brain")?;
    let n = rec.get("navigator").unwrap_or(&Value::Null);
    let ty = rec.get("type").and_then(Value::as_str).unwrap_or("").to_string();
    let prefab_id = rec.get("prefabID").and_then(Value::as_u64).unwrap_or(0) as u32;
    let senses = Params {
        memory_duration: num(b, "MemoryDuration", 10.0),
        max_range: num(b, "SenseRange", 10.0),
        target_lost_range: num(b, "TargetLostRange", 40.0),
        vision_cone: num(b, "VisionCone", -0.8),
        check_vision: flag(b, "CheckVisionCone"),
        check_los: flag(b, "CheckLOS"),
        ignore_non_vision_sneakers: flag(b, "IgnoreNonVisionSneakers"),
        listen_range: num(b, "ListenRange", 0.0),
        hostile_targets_only: flag(b, "HostileTargetsOnly"),
        sense_friendlies: b.get("MaxGroupSize").and_then(Value::as_i64).unwrap_or(0) > 0,
        ignore_safe_zone_players: flag(b, "IgnoreSafeZonePlayers"),
        ignore_tutorial_players: false,
        sense_types: sense_types(b.get("SenseTypes")),
        refresh_known_los: flag(b, "RefreshKnownLOS"),
        // AIBrainSenses.HumanKnownPlayersLOSUpdateInterval / KnownPlayersLOSUpdateInterval
        known_players_los_interval: if ty == "ScarecrowNPC" { 0.5 } else { 0.2 },
        ignore_sneakers_max_distance: num(b, "IgnoreSneakersMaxDistance", 4.0),
        ignore_non_vision_max_distance: num(b, "IgnoreNonVisionMaxDistance", 15.0),
        owner_kind: if ty == "ScarecrowNPC" { OwnerKind::Scarecrow } else { OwnerKind::Human },
        owner_prefab_id: prefab_id,
    };
    let nav = NavParams {
        face_target_chase_distance: num(n, "FaceTargetChaseDistance", 10.0),
        best_movement_point_max_distance: num(n, "BestMovementPointMaxDistance", 10.0),
        can_path_find_to_chase_target_if_no_move_point: flag(n, "CanPathFindToChaseTargetIfNoMovePoint"),
        path_find_chase_los_distance_multiplier: num(n, "PathFindChaseLOSDistanceMultiplier", 1.5),
        path_find_chase_los_attempt_count: n.get("PathFindChaseLOSAttemptCount").and_then(Value::as_i64).unwrap_or(5) as i32,
        can_use_random_move_point_if_non_found: flag(n, "CanUseRandomMovePointIfNonFound"),
        max_roam_distance_from_home: num(n, "MaxRoamDistanceFromHome", -1.0),
        best_roam_point_max_distance: num(n, "BestRoamPointMaxDistance", 20.0),
        best_cover_point_max_distance: num(n, "BestCoverPointMaxDistance", 20.0),
        face_move_towards_target: flag(n, "FaceMoveTowardsTarget"),
        move_towards_speed: speed(n.get("MoveTowardsSpeed")),
    };
    let navigator = Navigator {
        current_speed_fraction: 1.0,
        can_use_navmesh: flag(n, "CanUseNavMesh"),
        can_use_base_nav: flag(n, "CanUseBaseNav"),
        stopping_distance: num(n, "StoppingDistance", 0.5),
        speed_fractions: [
            num(n, "FastSpeedFraction", 1.0),
            num(n, "NormalSpeedFraction", 0.5),
            num(n, "SlowSpeedFraction", 0.3),
            num(n, "SlowestSpeedFraction", 0.16),
        ],
        speed_based_avoidance_priority: flag(n, "SpeedBasedAvoidancePriority"),
        cv: NavConvars::default(),
        ..Default::default()
    };
    // InitializeAI: an empty `Designs` gets `DefaultDesignSO`.
    let mut designs: Vec<String> =
        rec.get("designs").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    if designs.is_empty() {
        designs.extend(rec.get("defaultDesign").and_then(Value::as_str).map(str::to_owned));
    }
    Some(NpcPrefab {
        path: rec.get("path").and_then(Value::as_str).unwrap_or("").to_string(),
        prefab_id,
        brain_type: rec.get("brainType").and_then(Value::as_str).unwrap_or("").to_string(),
        ty,
        designs,
        senses,
        nav,
        navigator,
        agent: rec.get("agent").filter(|a| a.is_object()).and_then(|a| agent(a, rec.get("agentSettings"))),
        can_be_blinded: flag(b, "CanBeBlinded"),
        allowed_to_sleep: b.get("AllowedToSleep").and_then(Value::as_bool).unwrap_or(true),
        heal_below: num(b, "HealBelowHealthFraction", 0.5),
        heal_chance: num(b, "HealChance", 0.5),
        attack_range_multiplier: num(b, "AttackRangeMultiplier", 1.0),
        movement_tick_start_delay: num(b, "MovementTickStartDelay", 1.0),
        speed: num(n, "Speed", 5.0),
        acceleration: num(n, "Acceleration", 5.0),
        turn_speed: num(n, "TurnSpeed", 10.0),
    })
}

/// Every prefab record of an `npcs.json`.
pub fn parse_all(npcs: &Value) -> Vec<NpcPrefab> {
    npcs.get("prefabs").and_then(Value::as_array).into_iter().flatten().filter_map(parse).collect()
}
