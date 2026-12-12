//! `other` group, area world (SpawnGroup, NPCSpawner, Climate, ServerOcclusion, NetworkVisibilityGrid, ServerMgr,
//! CargoShip, PuzzleReset, BaseMission, managers and singletons): hand field entries (research/emit/FIELDS.md).
//! Owner: fields-ai. Unported rows: out/fields-ai/UNPORTED.md.
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::*;
use serde_json::Value;

use crate::conn::server_mgr_port::ServerMgrState;
use crate::events::cargo::data::CargoData;
use crate::notify::relationship_port::ManagerState;
use crate::probe::V;
use crate::vector::FromValue;
use crate::vector::fields::UNMODELLED;
use crate::world::terrain_meta_port::TerrainMeta;

fn decode<T: FromValue>(v: &Value) -> Result<T, String> {
    T::from_value(v).ok_or_else(|| format!("can't decode {v}"))
}

/// field: CargoShip.currentThrottle
/// field: CargoShip.currentTurnSpeed
/// field: CargoShip.currentVelocity
/// field: CargoShip.hornCount
/// field: CargoShip.lastSpeed
/// field: CargoShip.targetNodeIndex
/// field: CargoShip.turnScale
crate::part_fields!(crate::events::cargo::CargoShip {
    "currentThrottle" => |c| c.throttle;
    "currentTurnSpeed" => |c| c.turn_speed;
    "currentVelocity" => |c| c.velocity;
    "hornCount" => |c| c.horn_count;
    "lastSpeed" => |c| c.last_speed;
    "targetNodeIndex" => |c| c.target_node;
    "turnScale" => |c| c.turn_scale;
});

/// field: CargoShip.hasCalculatedApproaches
inventory::submit! {
    crate::watch::Static {
        path: "CargoShip.hasCalculatedApproaches",
        read: |w| w.get_resource::<CargoData>().map_or(V::Null, |c| V::from(c.approaches_calculated)),
        set: Some(|w, v| {
            let x = decode::<bool>(v)?;
            w.get_resource_mut::<CargoData>().ok_or(UNMODELLED)?.approaches_calculated = x;
            Ok(())
        }),
    }
}

/// field: ServerMgr.<FrameCount>k__BackingField
inventory::submit! {
    crate::watch::Static {
        path: "ServerMgr.<FrameCount>k__BackingField",
        read: |w| w.get_resource::<ServerMgrState>().map_or(V::Null, |s| V::from(s.frame_count)),
        set: Some(|w, v| {
            let x = decode::<i32>(v)?;
            w.get_resource_mut::<ServerMgrState>().ok_or(UNMODELLED)?.frame_count = x;
            Ok(())
        }),
    }
}

/// field: TerrainMeta.<Position>k__BackingField
/// field: TerrainMeta.<Size>k__BackingField
/// field: TerrainMeta.<OneOverSize>k__BackingField
macro_rules! terrain_meta {
    ($($path:literal => $f:ident;)*) => {$(
        inventory::submit! {
            crate::watch::Static { path: $path, read: |w| TerrainMeta::of(w).map_or(V::Null, |t| V::from(t.$f)), set: None }
        }
    )*};
}
terrain_meta! {
    "TerrainMeta.<Position>k__BackingField" => position;
    "TerrainMeta.<Size>k__BackingField" => size;
    "TerrainMeta.<OneOverSize>k__BackingField" => one_over_size;
}

/// field: RelationshipManager.lastReputationUpdateIndex
inventory::submit! {
    crate::watch::Field {
        path: "lastReputationUpdateIndex",
        read: |w, e| {
            let s = w.get_resource::<ManagerState>().filter(|s| s.server_instance == Some(e))?;
            Some(V::from(s.last_reputation_update_index as i32))
        },
        set: Some(|w, e, v| {
            let x = decode::<i32>(v)?;
            let mut s = w.get_resource_mut::<ManagerState>().filter(|s| s.server_instance == Some(e)).ok_or(UNMODELLED)?;
            s.last_reputation_update_index = usize::try_from(x).map_err(|_| format!("negative index {x}"))?;
            Ok(())
        }),
    }
}

fn powergrid(w: &World, e: Entity) -> bool {
    crate::deployable::ctx::is(w, e, "PowergridManager")
}

/// field: PowergridManager.__sync_CurrentStage
inventory::submit! {
    crate::watch::Field {
        path: "__sync_CurrentStage",
        read: |w, e| powergrid(w, e).then(|| V::from(crate::io::powergrid_port::current_stage(w, e))),
        // see ai.rs write_var: the auto-saved bytes are overwritten, no send queued
        set: Some(|w, e, v| {
            let x = decode::<i32>(v)?;
            if !powergrid(w, e) {
                return Err(UNMODELLED.into());
            }
            let b = crate::entity::sync_vars::bytes_mut(w, e).ok_or(UNMODELLED)?;
            b.get_mut(0..4).ok_or("sync var bytes run short")?.copy_from_slice(&x.to_le_bytes());
            Ok(())
        }),
    }
}
