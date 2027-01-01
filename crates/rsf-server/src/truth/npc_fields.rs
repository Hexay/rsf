//! NPC prefab fields beyond the player's: `ScientistNPC`'s radio chatter and the scientist a
//! `BoatAI` fills its boat with (`spawn_group::boat`).

use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NpcFields {
    /// `BaseNPC2.mass`
    pub mass: Option<f32>,
    pub scientist: Option<ScientistFields>,
    /// `BoatAI._scientistPrefab`'s resource path.
    pub boat_scientist: Option<String>,
    pub boat_ai: Option<BoatAiFields>,
    /// `AttackEntity`'s AI fields (held weapons).
    pub ai_attack: Option<AiAttack>,
    /// `HumanNPC`'s fire tuning.
    pub human: Option<HumanFields>,
    /// `ScarecrowNPC.RoamAroundHomePoint` (Scarecrow_Dungeon).
    pub roam_around_home_point: bool,
    pub talking: Option<super::talking_fields::TalkingFields>,
    pub swim: Option<SwimFields>,
}

/// `SwimmingNPC`'s serialized movement fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwimFields {
    pub min_speed: f32,
    pub max_speed: f32,
    pub min_turn_speed: f32,
    pub max_turn_speed: f32,
    pub obstacle_detection_radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AiAttack {
    pub attack_length_min: f32,
    pub attack_length_max: f32,
    pub attack_spacing: f32,
    pub effective_range: f32,
    pub ai_aim_cone: f32,
    pub npc_damage_scale: f32,
    pub ai_only_in_range: bool,
    /// `aiAimSwayOffset`, and `BaseProjectile.aimSway` / `aimSwaySpeed` (`ModifyAIAim`).
    pub ai_aim_sway_offset: f32,
    pub aim_sway: f32,
    pub aim_sway_speed: f32,
}

/// `BoatAI`'s general and collision-avoidance fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoatAiFields {
    pub auto_pursue: bool,
    pub think_time: f32,
    pub search_range: f32,
    pub awareness_distance: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HumanFields {
    pub short_range: f32,
    pub attack_length_max_short_range_scale: f32,
    pub aim_cone_scale: f32,
    pub damage_scale: f32,
}

fn num(v: &Value, k: &str, d: f64) -> f32 {
    v.get(k).and_then(Value::as_f64).unwrap_or(d) as f32
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScientistFields {
    /// `IdleChatterRepeatRange` (x, y).
    pub idle_chatter: (f32, f32),
    /// `radioChatterType == Idle`: SetChatterType(Idle) then never queues chatter.
    pub chatter_idle: bool,
    pub chatter_effects: Vec<String>,
    /// `deathStatName`.
    pub death_stat_name: String,
}

pub fn parse(v: &Value, chain: &[String]) -> NpcFields {
    let is = |t: &str| chain.iter().any(|c| c == t);
    let range = v.get("IdleChatterRepeatRange");
    let c = |k: &str, d: f64| range.and_then(|r| r.get(k)).and_then(Value::as_f64).unwrap_or(d) as f32;
    let effects = v.get("RadioChatterEffects").and_then(Value::as_array);
    NpcFields {
        mass: is("BaseNPC2").then(|| num(v, "mass", 45.0)),
        scientist: is("ScientistNPC").then(|| ScientistFields {
            idle_chatter: (c("x", 10.0), c("y", 15.0)),
            chatter_idle: v.get("radioChatterType").and_then(Value::as_str) == Some("Idle"),
            chatter_effects: effects.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(),
            death_stat_name: v.get("deathStatName").and_then(Value::as_str).unwrap_or_default().to_owned(),
        }),
        boat_scientist: is("BoatAI").then(|| v.get("_scientistPrefab")?.as_str().filter(|s| !s.is_empty()).map(str::to_owned)).flatten(),
        boat_ai: is("BoatAI").then(|| BoatAiFields {
            auto_pursue: v.get("_autoPursue").and_then(Value::as_bool).unwrap_or(false),
            think_time: num(v, "_thinkTime", 5.0),
            search_range: num(v, "_searchRange", 50.0),
            awareness_distance: num(v, "_awarenessDistance", 0.0),
        }),
        ai_attack: is("AttackEntity").then(|| AiAttack {
            attack_length_min: num(v, "attackLengthMin", -1.0),
            attack_length_max: num(v, "attackLengthMax", -1.0),
            attack_spacing: num(v, "attackSpacing", 0.0),
            effective_range: num(v, "effectiveRange", 1.0),
            ai_aim_cone: num(v, "aiAimCone", 0.0),
            npc_damage_scale: num(v, "npcDamageScale", 1.0),
            ai_only_in_range: v.get("aiOnlyInRange").and_then(Value::as_bool).unwrap_or(false),
            ai_aim_sway_offset: num(v, "aiAimSwayOffset", 0.0),
            aim_sway: num(v, "aimSway", 3.0),
            aim_sway_speed: num(v, "aimSwaySpeed", 1.0),
        }),
        human: is("HumanNPC").then(|| HumanFields {
            short_range: num(v, "shortRange", 10.0),
            attack_length_max_short_range_scale: num(v, "attackLengthMaxShortRangeScale", 1.0),
            aim_cone_scale: num(v, "aimConeScale", 2.0),
            damage_scale: num(v, "damageScale", 1.0),
        }),
        roam_around_home_point: v.get("RoamAroundHomePoint").and_then(Value::as_bool).unwrap_or(false),
        talking: super::talking_fields::parse(v, chain),
        swim: is("SwimmingNPC").then(|| SwimFields {
            min_speed: num(v, "minSpeed", 0.0),
            max_speed: num(v, "maxSpeed", 0.0),
            min_turn_speed: num(v, "minTurnSpeed", 0.25),
            max_turn_speed: num(v, "maxTurnSpeed", 2.0),
            obstacle_detection_radius: num(v, "obstacleDetectionRadius", 1.0),
        }),
    }
}
