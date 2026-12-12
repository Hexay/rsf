//! `other` group, area ai (BoatAI, PatrolHelicopterAI, BradleyAPC, CH47*, NPCPlayer, BaseNavigator, SimpleShark,
//! Rust.Ai.Gen2.*): hand field entries (research/emit/FIELDS.md). Gen2 brain::vector rows go in the brains'
//! own accessors (animal/brain/vector.rs). Owner: fields-small.
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::Vec3;

use crate::events::bradley::Bradley;
use crate::events::bradley::scientists::Crew;
use crate::events::bradley::spawner::LaunchSpawned;
use crate::probe::V;
use crate::spawn_group::boat::BoatAi;
use crate::spawn_group::boat_ai::Brain as BoatBrain;
use crate::vector::fields::UNMODELLED;
use crate::vector::{FromValue, Json};

/// field: BradleyAPC.brake
/// field: BradleyAPC.currentPathIndex
/// field: BradleyAPC.currentSpeedZoneLimit
/// field: BradleyAPC.desiredAimVector
/// field: BradleyAPC.desiredTopTurretAimVector
/// field: BradleyAPC.lastLateUpdate
/// field: BradleyAPC.mainGunTarget
/// field: BradleyAPC.nextCoaxTime
/// field: BradleyAPC.nextEngagementPathTime
/// field: BradleyAPC.nextPatrolTime
/// field: BradleyAPC.nextTopTurretTime
/// field: BradleyAPC.numCoaxBursted
/// field: BradleyAPC.numberOfScientistsToSpawn
/// field: BradleyAPC.pathLooping
/// field: BradleyAPC.turning
crate::part_fields!(Bradley {
    "brake" => |b| b.brake;
    "currentPathIndex" => |b| b.index;
    "currentSpeedZoneLimit" => |b| b.speed_zone_limit;
    "desiredAimVector" => |b| b.desired_aim;
    "desiredTopTurretAimVector" => |b| b.desired_top_aim;
    "lastLateUpdate" => |b| b.last_late_update;
    "mainGunTarget" => |b| b.main_gun_target;
    "nextCoaxTime" => |b| b.next_coax_time;
    "nextEngagementPathTime" => |b| b.next_engagement_path_time;
    "nextPatrolTime" => |b| b.next_patrol_time;
    "nextTopTurretTime" => |b| b.next_top_turret_time;
    "numCoaxBursted" => |b| b.num_coax_bursted;
    "numberOfScientistsToSpawn" => |b| b.scientists_to_spawn;
    "pathLooping" => |b| b.looping;
    "turning" => |b| b.turning;
});

/// field: BradleyAPC.mountingScientists
/// field: BradleyAPC.inDeployedState
crate::part_fields!(Crew {
    "mountingScientists" => |c| c.mounting;
    "inDeployedState" => |c| c.deployed;
});

/// field: CH47HelicopterAIController._aimDirection
/// field: CH47HelicopterAIController._moveTarget
/// field: CH47HelicopterAIController.aimDirOverride
/// field: CH47HelicopterAIController.altOverride
/// field: CH47HelicopterAIController.altitudeProtection
/// field: CH47HelicopterAIController.currentDesiredAltitude
// hoverHeight stays unregistered: SkyLantern's unported hoverHeight would read null against vanilla
crate::part_fields!(crate::events::ch47::Ch47 {
    "_aimDirection" => |h| h.aim_dir;
    "_moveTarget" => |h| h.move_target;
    "aimDirOverride" => |h| h.aim_override;
    "altOverride" => |h| h.alt_override;
    "altitudeProtection" => |h| h.alt_protection;
    "currentDesiredAltitude" => |h| h.desired_alt;
});

// ours marks the launch-site spawn instead (`spawner::LaunchSpawned`)
/// field: BradleyAPC.RoadSpawned
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "RoadSpawned",
        read: |w, e| w.get::<Bradley>(e).map(|_| V::Bool(w.get::<LaunchSpawned>(e).is_none())),
        set: Some(|w, e, v| {
            w.get::<Bradley>(e).ok_or(UNMODELLED)?;
            match v.as_bool().ok_or_else(|| format!("not a bool: {v}"))? {
                true => w.entity_mut(e).remove::<LaunchSpawned>(),
                false => w.entity_mut(e).insert(LaunchSpawned),
            };
            Ok(())
        }),
    }
}

// a BoatAI's state lives on its boat (`spawn_group::boat_ai`); `e` is the BoatAI entity
fn boat_brain(w: &World, ai: Entity) -> Option<&BoatBrain> {
    w.get::<BoatBrain>(w.get::<BoatAi>(ai)?.boat)
}

fn set_boat_brain<T: FromValue>(w: &mut World, ai: Entity, v: &Json, put: fn(&mut BoatBrain, T)) -> Result<(), String> {
    let boat = w.get::<BoatAi>(ai).ok_or(UNMODELLED)?.boat;
    let x = T::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    put(&mut *w.get_mut::<BoatBrain>(boat).ok_or(UNMODELLED)?, x);
    Ok(())
}

/// `BoatAI` fields on its boat's brain, read and set as `$t`.
macro_rules! boat_ai_fields {
    ($($path:literal: $t:ty => |$b:ident| $place:expr;)*) => {$(
        crate::probe::inventory::submit! {
            crate::watch::Field {
                path: $path,
                read: |w, e| boat_brain(w, e).map(|$b| V::from($place)),
                set: Some(|w, e, v| set_boat_brain(w, e, v, |$b, x: $t| $place = x)),
            }
        }
    )*};
}

/// field: BoatAI.<ProtectionCenter>k__BackingField
/// field: BoatAI.<ProtectionRadius>k__BackingField
/// field: BoatAI._driveDirection
/// field: BoatAI._driveLockTimer
/// field: BoatAI._stuckTimer
boat_ai_fields! {
    "<ProtectionCenter>k__BackingField": Vec3 => |b| b.protection.0;
    "<ProtectionRadius>k__BackingField": f32 => |b| b.protection.1;
    "_driveDirection": i32 => |b| b.drive_dir;
    "_driveLockTimer": f32 => |b| b.drive_lock;
    "_stuckTimer": f32 => |b| b.stuck;
}

/// field: BoatAI._driverNpc
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "_driverNpc",
        read: |w, e| boat_brain(w, e).map(|b| b.driver.map_or(V::Null, |d| V::ent(w, d))),
        set: Some(|w, e, v| {
            let d = crate::vector::net_entity(w, v)?;
            let boat = w.get::<BoatAi>(e).ok_or(UNMODELLED)?.boat;
            w.get_mut::<BoatBrain>(boat).ok_or(UNMODELLED)?.driver = d;
            Ok(())
        }),
    }
}
