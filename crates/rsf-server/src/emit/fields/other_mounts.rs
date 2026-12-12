//! `other` group, area mounts (RidableHorse and ridden animals): hand field entries (research/emit/FIELDS.md).
//! Owner: fields-small.
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::{Entity, World};
use rsf_vehicle::horse::Horse;

use crate::probe::V;
use crate::vector::fields::UNMODELLED;
use crate::vector::{FromValue, Json};
use crate::vehicle::engine::Engine;

fn horse(w: &World, e: Entity) -> Option<&Horse> {
    w.get::<Engine>(e).filter(|en| matches!(en.0.kind, rsf_vehicle::Kind::Horse)).map(|en| &en.0.horse)
}

fn set_horse<T: FromValue>(w: &mut World, e: Entity, v: &Json, put: fn(&mut Horse, T)) -> Result<(), String> {
    // a horse ours runs without the vehicle model (no Engine) doesn't model these
    horse(w, e).ok_or(UNMODELLED)?;
    let x = T::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    put(&mut w.get_mut::<Engine>(e).ok_or(UNMODELLED)?.0.horse, x);
    Ok(())
}

/// `RidableHorse` fields on the horse model (`rsf_vehicle::horse::Horse`), read and set as `$t`.
macro_rules! horse_fields {
    ($($path:literal: $t:ty => |$h:ident| $place:expr;)*) => {$(
        crate::probe::inventory::submit! {
            crate::watch::Field {
                path: $path,
                read: |w, e| horse(w, e).map(|$h| V::from($place)),
                set: Some(|w, e, v| set_horse(w, e, v, |$h, x: $t| $place = x)),
            }
        }
    )*};
}

/// field: RidableHorse.throttleInput
/// field: RidableHorse.steerInput
/// field: RidableHorse.steerInputDownTime
/// field: RidableHorse.forwardInputDown
/// field: RidableHorse.backwardInputDown
/// field: RidableHorse.duckInputDown
/// field: RidableHorse.duckDoubleTapped
/// field: RidableHorse.nextTerrainCheckTime
/// field: RidableHorse.onIdealTerrain
/// field: RidableHorse.nextGroundNormalCheckTime
/// field: RidableHorse.nextAutoAvoidanceCheckTime
/// field: RidableHorse.avoidanceSteeringInput
/// field: RidableHorse.lastMovingTime
/// field: RidableHorse.lastRoughTerrainTime
/// field: RidableHorse.<isGrounded>k__BackingField
/// field: RidableHorse.normalVariation
/// field: RidableHorse.<isStanding>k__BackingField
/// field: RidableHorse.nextStandTime
/// field: RidableHorse.wasSleeping
/// field: RidableHorse.nextCollisionDamageTime
/// field: RidableHorse.lastRiddenTime
horse_fields! {
    "lastRiddenTime": f32 => |h| h.last_ridden;
    "throttleInput": f32 => |h| h.throttle;
    "steerInput": f32 => |h| h.steer;
    "steerInputDownTime": f32 => |h| h.steer_down;
    "forwardInputDown": bool => |h| h.forward_down;
    "backwardInputDown": bool => |h| h.backward_down;
    "duckInputDown": bool => |h| h.duck_down;
    "duckDoubleTapped": bool => |h| h.duck_double_tapped;
    "nextTerrainCheckTime": f32 => |h| h.next_terrain_check;
    "onIdealTerrain": bool => |h| h.on_ideal;
    "nextGroundNormalCheckTime": f32 => |h| h.next_ground_check;
    "nextAutoAvoidanceCheckTime": f32 => |h| h.next_avoid_check;
    "avoidanceSteeringInput": i32 => |h| h.avoid_steer;
    "lastMovingTime": f32 => |h| h.last_moving;
    "lastRoughTerrainTime": f32 => |h| h.last_rough;
    "<isGrounded>k__BackingField": bool => |h| h.grounded;
    "normalVariation": f32 => |h| h.normal_variation;
    "<isStanding>k__BackingField": bool => |h| h.standing;
    "nextStandTime": f32 => |h| h.next_stand;
    "wasSleeping": bool => |h| h.was_sleeping;
    "nextCollisionDamageTime": f32 => |h| h.next_collision_damage;
}

// `HorseAvoidanceState`: Normal 0, AvoidingObstacle 1
/// field: RidableHorse.currentAvoidanceState
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "currentAvoidanceState",
        read: |w, e| horse(w, e).map(|h| V::Int(i64::from(h.avoiding))),
        set: Some(|w, e, v| set_horse(w, e, v, |h, x: i32| h.avoiding = x == 1)),
    }
}
