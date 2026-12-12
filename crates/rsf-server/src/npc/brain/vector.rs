//! A Gen1 brain's `BaseAIBrain` and `BaseNavigator` fields by vanilla name, for the emit bind's
//! brain-part fallback; the twin of animal/brain/vector.rs (research/emit/FIELDS.md § Entry).
// TODO(emit): called from emit/bind/part.rs `brain_part` once fix-emitscale lands it
#![allow(dead_code)]

use bevy_ecs::prelude::*;
use rsf_npc::brain::Core;
use serde_json::{Map, Value};

use super::{Body, Kind, NpcBrain};
use crate::animal::brain::vector::fields::{Row, row, rows};

/// Components whose fields live on the brain.
pub const PARTS: [&str; 2] = ["BaseAIBrain", "BaseNavigator"];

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

enum Hit {
    Core(&'static Row<Core>),
    Body(&'static Row<Body>),
}

fn hit(ty: &str, field: &str) -> Option<Hit> {
    match ty {
        "BaseAIBrain" => row(CORE, field).map(Hit::Core).or_else(|| row(BRAIN_BODY, field).map(Hit::Body)),
        "BaseNavigator" => row(NAVIGATOR, field).map(Hit::Body),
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
    with_brain(world, e, |c, b| {
        hits.iter()
            .map(|(k, h)| {
                let v = match h {
                    Hit::Core(r) => (r.1)(c),
                    Hit::Body(r) => (r.1)(b),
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
    let r = with_brain(world, e, |c, b| match h {
        Hit::Core(r) => (r.2)(c, v),
        Hit::Body(r) => (r.2)(b, v),
    });
    Some(r.unwrap_or_else(|| Err(NO_BRAIN.into())))
}
