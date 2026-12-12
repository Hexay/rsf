//! A Gen1 brain's `BaseAIBrain`, `BaseNavigator` and `AIBrainSenses` fields by vanilla name, for the
//! emit bind's brain-part fallback; the twin of animal/brain/vector.rs (research/emit/FIELDS.md § Entry).

use bevy_ecs::prelude::*;
use rsf_npc::brain::Core;
use serde_json::{Map, Value};

use super::{Body, Kind, NpcBrain};
use crate::animal::brain::vector::fields::{Row, row, rows};
use crate::entity::Networkable;
use crate::probe::V;

/// Components (and `AIBrainSenses`, a plain class the brain holds) whose fields live on the brain.
pub const PARTS: [&str; 3] = ["BaseAIBrain", "BaseNavigator", "AIBrainSenses"];

const NO_BRAIN: &str = "no Gen1 brain on this (class not in npcs.json, or rsf.npc.live off)";

const CORE: &[Row<Core>] = rows!(Core {
    "<Age>k__BackingField" => |c| c.age, f32;
    "lastThinkTime" => |c| c.last_think_time, f32;
    "sleeping" => |c| c.sleeping, bool;
    "disabled" => |c| c.disabled, bool;
    "currentStateContainerID" => |c| c.current_container, i32;
    "HealBelowHealthFraction" => |c| c.heal_below_health_fraction, f32;
    "HealChance" => |c| c.heal_chance, f32;
});

const BRAIN_BODY: &[Row<Body>] = rows!(Body {
    "lastMovementTickTime" => |b| b.last_move_tick, f32;
});

const NAVIGATOR: &[Row<Body>] = rows!(Body {
    "lastSetDestinationTime" => |b| b.navigator.last_set_destination_time, f32;
    "paused" => |b| b.navigator.paused, bool;
    "currentSpeedFraction" => |b| b.navigator.current_speed_fraction, f32;
    "stuckTimer" => |b| b.navigator.stuck_timer, f32;
    "stuckCheckPosition" => |b| b.navigator.stuck_check_position, v3;
    "StoppingDistance" => |b| b.navigator.stopping_distance, f32;
    "CanUseNavMesh" => |b| b.navigator.can_use_navmesh, bool;
    "CanUseBaseNav" => |b| b.navigator.can_use_base_nav, bool;
    "FastSpeedFraction" => |b| b.navigator.speed_fractions[0], f32;
    "NormalSpeedFraction" => |b| b.navigator.speed_fractions[1], f32;
    "SlowSpeedFraction" => |b| b.navigator.speed_fractions[2], f32;
    "SlowestSpeedFraction" => |b| b.navigator.speed_fractions[3], f32;
    "SpeedBasedAvoidancePriority" => |b| b.navigator.speed_based_avoidance_priority, bool;
});

// vectors record `ignoreSafeZonePlayers`; emitted bodies name the auto-property's backing field
const SENSES: &[Row<Body>] = rows!(Body {
    "MemoryDuration" => |b| b.senses.p.memory_duration, f32;
    "maxRange" => |b| b.senses.p.max_range, f32;
    "targetLostRange" => |b| b.senses.p.target_lost_range, f32;
    "visionCone" => |b| b.senses.p.vision_cone, f32;
    "checkVision" => |b| b.senses.p.check_vision, bool;
    "checkLOS" => |b| b.senses.p.check_los, bool;
    "ignoreNonVisionSneakers" => |b| b.senses.p.ignore_non_vision_sneakers, bool;
    "listenRange" => |b| b.senses.p.listen_range, f32;
    "hostileTargetsOnly" => |b| b.senses.p.hostile_targets_only, bool;
    "senseFriendlies" => |b| b.senses.p.sense_friendlies, bool;
    "ignoreSafeZonePlayers" => |b| b.senses.p.ignore_safe_zone_players, bool;
    "<ignoreSafeZonePlayers>k__BackingField" => |b| b.senses.p.ignore_safe_zone_players, bool;
    "ignoreTutorialPlayers" => |b| b.senses.p.ignore_tutorial_players, bool;
    "senseTypes" => |b| b.senses.p.sense_types, i32;
    "refreshKnownLOS" => |b| b.senses.p.refresh_known_los, bool;
    "knownPlayersLOSUpdateInterval" => |b| b.senses.p.known_players_los_interval, f32;
    "nextUpdateTime" => |b| b.senses.next_update_time, f32;
    "nextKnownPlayersLOSUpdateTime" => |b| b.senses.next_known_players_los_update_time, f32;
    "LastThreatTimestamp" => |b| b.senses.last_threat_timestamp, f32;
});

const SENSES_CORE: &[Row<Core>] = rows!(Core {
    "TimeInAgressiveState" => |c| c.time_in_aggressive, f32;
});

/// References that resolve to the brain's own entity: every Gen1 brain ours runs sits on its owner, a
/// player, and keeps its senses there, so the bind reaches `AIBrainSenses` as that entity (`PARTS`).
const BRAIN_REFS: [&str; 1] = ["<Senses>k__BackingField"];
/// `AIBrainSenses`' owner as entity, brain, `IAIAttack`, `IAISenses` and player (see [`BRAIN_REFS`]).
const OWNER_REFS: [&str; 5] = ["owner", "brain", "ownerAttack", "ownerSenses", "playerOwner"];

enum Hit {
    Core(&'static Row<Core>),
    Body(&'static Row<Body>),
    Owner,
}

fn hit(ty: &str, field: &str) -> Option<Hit> {
    match ty {
        "BaseAIBrain" if BRAIN_REFS.contains(&field) => Some(Hit::Owner),
        "BaseAIBrain" => row(CORE, field).map(Hit::Core).or_else(|| row(BRAIN_BODY, field).map(Hit::Body)),
        "BaseNavigator" => row(NAVIGATOR, field).map(Hit::Body),
        "AIBrainSenses" if OWNER_REFS.contains(&field) => Some(Hit::Owner),
        "AIBrainSenses" => row(SENSES, field).map(Hit::Body).or_else(|| row(SENSES_CORE, field).map(Hit::Core)),
        _ => None,
    }
}

/// `f` on `e`'s brain core and body, change detection untouched (a read must not mark it).
fn with_brain<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut Core, &mut Body) -> R) -> Option<R> {
    let mut m = world.get_mut::<NpcBrain>(e)?;
    let nb: &mut NpcBrain = m.bypass_change_detection();
    let core = match &mut nb.kind {
        Kind::Scientist(b) => &mut b.core,
        Kind::Scarecrow(b) => &mut b.core,
    };
    Some(f(core, nb.body.as_mut()?.get_mut()))
}

/// The brain fields among `keys` of `e`'s component `ty`; a key left out is not a brain field.
pub fn read(world: &mut World, e: Entity, ty: &str, keys: &[&str]) -> Map<String, Value> {
    let hits: Vec<(&str, Hit)> = keys.iter().filter_map(|k| Some((*k, hit(ty, k)?))).collect();
    if hits.is_empty() {
        return Map::new();
    }
    let own = world.get::<Networkable>(e).map_or(V::Null, |n| V::Id(n.id.0));
    with_brain(world, e, |c, b| {
        hits.iter()
            .map(|(k, h)| {
                let v = match h {
                    Hit::Core(r) => (r.1)(c),
                    Hit::Body(r) => (r.1)(b),
                    Hit::Owner => own.clone(),
                };
                ((*k).to_owned(), v.json())
            })
            .collect()
    })
    .unwrap_or_default()
}

/// Writes `ty.field` on `e`'s brain; `None` = not a brain field (try the registry).
pub fn set(world: &mut World, e: Entity, ty: &str, field: &str, v: &Value) -> Option<Result<(), String>> {
    let h = hit(ty, field)?;
    let own = world.get::<Networkable>(e).map(|n| n.id.0);
    let r = with_brain(world, e, |c, b| match h {
        Hit::Core(r) => (r.2)(c, v),
        Hit::Body(r) => (r.2)(b, v),
        Hit::Owner if v.as_u64().is_some() && v.as_u64() == own => Ok(()),
        Hit::Owner => Err(format!("{ty}.{field}: ours' brain and senses belong to their own entity, not {v}")),
    });
    Some(r.unwrap_or_else(|| Err(NO_BRAIN.into())))
}
