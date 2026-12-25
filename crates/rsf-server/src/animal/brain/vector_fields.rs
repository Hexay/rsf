//! Gen2 part fields beyond the bench's own (vector.rs `read_one`), for the emit bind's brain-part
//! fallback (research/emit/FIELDS.md § Entry): `RustNavMeshAgent` off the agent, `SenseComponent`
//! off the senses (any Gen2 host) or `detect`, and `NPCEncounterTimer`, off an animal brain's parts.
//! Struct members take the tap's dotted path (`_nextPositionNS.Value`, `desiredSwimDepth.currentValue`).

use rsf_ai::agent::Agent;
use rsf_ai::senses::Senses;
use serde_json::Value;

use super::super::Parts;
use crate::probe::V;
use crate::vector::FromValue;

/// A field: its vanilla name, reader and writer.
pub type Row<T> = (&'static str, fn(&T) -> V, fn(&mut T, &Value) -> Result<(), String>);

pub fn de<T: FromValue>(v: &Value) -> Result<T, String> {
    T::from_value(v).ok_or_else(|| format!("can't decode {v}"))
}

pub fn de3(v: &Value) -> Result<[f32; 3], String> {
    de::<rsf_physics::Vec3>(v).map(|p| [p.x, p.y, p.z])
}

pub fn de_opt<T: FromValue>(v: &Value) -> Result<Option<T>, String> {
    if v.is_null() { Ok(None) } else { de(v).map(Some) }
}

pub fn de_id(v: &Value) -> Result<Option<u64>, String> {
    if v.is_null() { Ok(None) } else { v.as_u64().map(Some).ok_or_else(|| format!("not a net id: {v}")) }
}

/// The `hasX` flag of an `Option`: its position has a row of its own.
fn present(at: &mut Option<[f32; 3]>, v: &Value) -> Result<(), String> {
    match (de::<bool>(v)?, at.is_some()) {
        (false, _) => *at = None,
        (true, true) => {}
        (true, false) => return Err("set, its position not (yet)".into()),
    }
    Ok(())
}

/// A `&[Row<T>]` from `"name" => |x| place, kind;` lines (kinds: the `@to` arms); `view`: places in `Agent::view`.
macro_rules! rows {
    // before the `$t:ty` arm: `view` would parse as a type there
    (view $t:ty { $($name:literal => |$x:ident| $place:expr, $kind:ident;)* }) => {
        &[$((
            $name,
            (|a: &$t| { let $x = a.view(); $crate::animal::brain::vector::fields::rows!(@to $kind, $place) }) as fn(&$t) -> $crate::probe::V,
            (|a: &mut $t, v: &::serde_json::Value| {
                let mut $x = a.view();
                $crate::animal::brain::vector::fields::rows!(@put $kind, $place, v).map(|()| a.set_view($x))
            }) as fn(&mut $t, &::serde_json::Value) -> Result<(), String>,
        )),*]
    };
    (@put some, $e:expr, $v:expr) => { $crate::animal::brain::vector::fields::present(&mut $e, $v) };
    (@put $k:ident, $e:expr, $v:expr) => { $crate::animal::brain::vector::fields::rows!(@from $k, $v).map(|y| $e = y) };
    (@to some, $e:expr) => { $crate::probe::V::Bool($e.is_some()) };
    (@from ov3, $v:expr) => { $crate::animal::brain::vector::fields::de3($v).map(Some) };
    ($t:ty { $($name:literal => |$x:ident| $place:expr, $kind:ident;)* }) => {
        &[$((
            $name,
            (|$x: &$t| $crate::animal::brain::vector::fields::rows!(@to $kind, $place)) as fn(&$t) -> $crate::probe::V,
            (|$x: &mut $t, v: &::serde_json::Value| $crate::animal::brain::vector::fields::rows!(@from $kind, v).map(|y| $place = y))
                as fn(&mut $t, &::serde_json::Value) -> Result<(), String>,
        )),*]
    };
    (@to ov3, $e:expr) => { $e.map_or($crate::probe::V::Null, |x| $crate::probe::V::Floats(x.to_vec())) };
    (@to bool, $e:expr) => { $crate::probe::V::Bool($e) };
    (@to f32, $e:expr) => { $crate::probe::V::F32($e) };
    (@to i32, $e:expr) => { $crate::probe::V::Int(i64::from($e)) };
    (@to v3, $e:expr) => { $crate::probe::V::Floats($e.to_vec()) };
    (@to id, $e:expr) => { $e.map_or($crate::probe::V::Null, $crate::probe::V::Id) };
    (@to of32, $e:expr) => { $e.map_or($crate::probe::V::Null, $crate::probe::V::F32) };
    (@to of64, $e:expr) => { $e.map_or($crate::probe::V::Null, $crate::probe::V::F64) };
    (@to since, $e:expr) => { $crate::probe::V::F32($e.0) };
    (@to until, $e:expr) => { $crate::probe::V::F32($e.0) };
    (@from since, $v:expr) => { $crate::animal::brain::vector::fields::de($v).map(rsf_ai::timer::TimeSince) };
    (@from until, $v:expr) => { $crate::animal::brain::vector::fields::de($v).map(rsf_ai::timer::TimeUntil) };
    (@from v3, $v:expr) => { $crate::animal::brain::vector::fields::de3($v) };
    (@from id, $v:expr) => { $crate::animal::brain::vector::fields::de_id($v) };
    (@from of32, $v:expr) => { $crate::animal::brain::vector::fields::de_opt($v) };
    (@from of64, $v:expr) => { $crate::animal::brain::vector::fields::de_opt($v) };
    (@from $k:ident, $v:expr) => { $crate::animal::brain::vector::fields::de($v) };
}
pub(crate) use rows;

/// `RustNavMeshAgent`'s fields ours keeps public (the rest are private to rsf-ai's `Agent`).
pub const AGENT: &[Row<Agent>] = rows!(Agent {
    "_nextPositionNS.Value" => |a| a.next, v3;
    "_velocityNS.Value" => |a| a.velocity, v3;
    "followingPath" => |a| a.following, bool;
    "_desiredSpeed" => |a| a.desired, f32;
    "gaitPenalty" => |a| a.gait_penalty, i32;
    "minimumGait" => |a| a.p.minimum_gait, i32;
    "sneakSpeed" => |a| a.p.speeds[0], f32;
    "walkSpeed" => |a| a.p.speeds[1], f32;
    "jogSpeed" => |a| a.p.speeds[2], f32;
    "runSpeed" => |a| a.p.speeds[3], f32;
    "fullSprintSpeed" => |a| a.p.speeds[5], f32;
    "canSwim" => |a| a.p.can_swim, bool;
    "canOpenDoors" => |a| a.p.can_open_doors, bool;
    "canSteer" => |a| a.p.can_steer, bool;
    "letUnityMoveAgentIfPossible" => |a| a.p.let_unity_move, bool;
    "_angularSpeed" => |a| a.p.angular_speed, f32;
    "maxTurnRadius" => |a| a.p.max_turn_radius, f32;
    "_baseOffset" => |a| a.p.base_offset, f32;
    "_stoppingDistance" => |a| a.p.stopping_distance, f32;
    "_updatePosition" => |a| a.p.update_position, bool;
    "_updateRotation" => |a| a.p.update_rotation, bool;
    "npcDoorsOpenForEntity" => |a| a.p.npc_doors_open_for_entity, bool;
    "_agentTypeRadius" => |a| a.p.agent_type_radius, f32;
    "emergencyDeceleration" => |a| a.p.emergency_deceleration, f32;
    "swimSpeed" => |a| a.ext.swim_speed, f32;
    "swimSprintSpeed" => |a| a.ext.swim_sprint_speed, f32;
    "desiredSwimDepth.currentValue" => |a| a.ext.desired_swim_depth, f32;
    "isScientist" => |a| a.ext.is_scientist, bool;
    "hasPendingTransform" => |a| a.ext.has_pending_transform, bool;
});

/// `RustNavMeshAgent`'s private fields, through rsf-ai's `Agent::view` / `set_view`.
pub const AGENT_VIEW: &[Row<Agent>] = rows!(view Agent {
    "previousPositionNS.Value" => |a| a.prev, v3;
    "_acceleration.currentValue" => |a| a.acceleration, f32;
    "deceleration.currentValue" => |a| a.deceleration, f32;
    "_autoBraking" => |a| a.auto_braking, bool;
    "remainingCornerTailDistance" => |a| a.tail, f32;
    "lastCornerIsEnd" => |a| a.last_is_end, bool;
    "cornersDirty" => |a| a.dirty, bool;
    "lastCornerPullPositionNS.Value" => |a| a.last_pull, v3;
    "lastCornerPullTime" => |a| a.last_pull_time, f32;
    "lastSeenTileVersion" => |a| a.seen_tiles, i32;
    "anchorCheckedTileDataVersion" => |a| a.anchor_data, i32;
    "lastCheckedFlagStamp" => |a| a.stamp, i32;
    "lastCheckedNpcDoors" => |a| a.last_npc_doors, bool;
    "hasPendingOptimize" => |a| a.pending_optimize, some;
    "pendingOptimizeTargetNS.Value" => |a| a.pending_optimize, ov3;
    "_stoppingDistanceOverride" => |a| a.stopping_override, f32;
    "lastFullPlanTime" => |a| a.last_full_plan, f32;
    "currentDeviation" => |a| a.deviation, f32;
    "hasCachedSteeringForward" => |a| a.cached_forward, some;
    "cachedSteeringForwardNS.Value" => |a| a.cached_forward, ov3;
    "_isStopped" => |a| a.stopped, bool;
});

/// `SenseComponent`'s fields on `Senses` (any Gen2 host).
pub const SENSES: &[Row<Senses>] = rows!(Senses {
    "lastTimeSwitchedTargetToFocusAggressor" => |s| s.last_switch_to_aggressor, of64;
    "TargetingCooldown" => |s| s.targeting_cooldown, f32;
    "SwitchTargetToFocusAggressorCooldown" => |s| s.switch_cooldown, f32;
    "timeToForgetSightings.currentValue" => |s| s.forget_after, f32;
});

/// `SenseComponent`'s detection fields on an animal brain's parts.
pub const DETECT: &[Row<Parts>] = rows!(Parts {
    "hearingRange" => |p| p.detect.hearing_range, f32;
    "noiseRangeMultiplier" => |p| p.detect.noise_range_multiplier, f32;
    "foodDetectionRange" => |p| p.detect.food_range, f32;
    "fireDetectionRange" => |p| p.detect.fire_range, f32;
    "_nearestFood" => |p| p.detect.nearest_food, id;
    "_nearestFire" => |p| p.detect.nearest_fire, id;
    "lastMeleeTime" => |p| p.detect.last_melee_time, of64;
});

/// `NPCEncounterTimer` on an animal brain's parts.
pub const ENCOUNTER: &[Row<Parts>] = rows!(Parts {
    "encounterRemainingTimeSeconds" => |p| p.encounter.remaining, of32;
    "_lastTickTime" => |p| p.encounter.last_tick, of64;
    "giveUpDurationSeconds" => |p| p.encounter.give_up_duration, f32;
});

/// `LivestockAnimal`'s owner state on a livestock FSM host (livestock/mod.rs `with_owner`); a
/// `TimeSince`/`TimeUntil` as its float, as restore.rs reads the tap's.
pub const LIVESTOCK: &[Row<rsf_ai::livestock::Livestock>] = rows!(rsf_ai::livestock::Livestock {
    "homePosition" => |l| l.home_position, v3;
    "startled" => |l| l.startled, bool;
    "findingItsFeet" => |l| l.finding_its_feet, bool;
    "poseHeldFor" => |l| l.pose_held_for, since;
    "headComingUpFor" => |l| l.head_coming_up_for, since;
    "lastLoudNoise" => |l| l.last_loud_noise, since;
    "lastAggression" => |l| l.last_aggression, since;
    "lastHerdDistress" => |l| l.last_herd_distress, since;
    "trustedNearbySeen" => |l| l.trusted_nearby_seen, since;
    "onItsFeetIn" => |l| l.on_its_feet_in, until;
    "trustedNearby" => |l| l.trusted_nearby, id;
    "curiousAbout" => |l| l.curious_about, id;
    "aggressor" => |l| l.aggressor, id;
    "grazingTrough" => |l| l.grazing_trough, id;
    "troughFullnessStored" => |l| l.trough_fullness_stored, f32;
    "TroughFullnessPerCalorie" => |l| l.params.trough_fullness_per_calorie, f32;
    "ConsumeSearchRadius" => |l| l.params.consume_search_radius, f32;
    "BarrelWaterPerDrink" => |l| l.params.barrel_water_per_drink, i32;
    "MinStandingWaterDepth" => |l| l.params.min_standing_water_depth, f32;
    "MaxStandingWaterDepth" => |l| l.params.max_standing_water_depth, f32;
    "hasHerdFleeHeading" => |l| l.herd.has_herd_flee_heading, bool;
    "herdFleeHeading" => |l| l.herd.herd_flee_heading, v3;
    "herdFleeHeadingSet" => |l| l.herd.herd_flee_heading_set, since;
    "lastHelpingFromTrough" => |l| l.herd.last_helping_from_trough, bool;
});

pub fn row<T>(rows: &'static [Row<T>], field: &str) -> Option<&'static Row<T>> {
    rows.iter().find(|r| r.0 == field)
}

pub fn agent_row(field: &str) -> Option<&'static Row<Agent>> {
    row(AGENT, field).or_else(|| row(AGENT_VIEW, field))
}

/// The `Parts` table holding `ty.field`, if any.
pub fn parts_row(ty: &str, field: &str) -> Option<&'static Row<Parts>> {
    match ty {
        "SenseComponent" => row(DETECT, field),
        "NPCEncounterTimer" => row(ENCOUNTER, field),
        _ => None,
    }
}
