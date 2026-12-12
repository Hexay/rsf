//! `other` group, area world (SpawnGroup, NPCSpawner, Climate, ServerOcclusion, NetworkVisibilityGrid, ServerMgr,
//! CargoShip, PuzzleReset, BaseMission, managers and singletons): hand field entries (research/emit/FIELDS.md).
//! Owner: fields-ai. Unported rows: out/fields-ai/UNPORTED.md.
#![allow(unused_doc_comments)]

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::other_building::class_fields;
use crate::events::cargo::data::CargoData;
use crate::probe::V;
use crate::vector::FromValue;
use crate::vector::fields::UNMODELLED;
use crate::world::terrain_meta_port::TerrainMeta;

fn decode<T: FromValue>(v: &Value) -> Result<T, String> {
    T::from_value(v).ok_or_else(|| format!("can't decode {v}"))
}

/// field: CargoShip.currentTurnSpeed
/// field: CargoShip.currentVelocity
/// field: CargoShip.hornCount
/// field: CargoShip.lastSpeed
/// field: CargoShip.targetNodeIndex
/// field: CargoShip.turnScale
class_fields!("CargoShip", crate::events::cargo::CargoShip {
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
            b.get_mut(0..4).ok_or(UNMODELLED)?.copy_from_slice(&x.to_le_bytes());
            Ok(())
        }),
    }
}
