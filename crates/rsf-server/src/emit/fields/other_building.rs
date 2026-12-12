//! `other` group, area building (Construction*, BuildingBlock, StabilityEntity, BuildingPrivlidge, Workbench, Socket_*,
//! DecayEntity, DroppedItem*): hand field entries (research/emit/FIELDS.md). Owner: fields-ai.
//! Unported rows: out/fields-ai/UNPORTED.md.
#![allow(unused_doc_comments)]

use crate::building::block::{Block, Decay};
use crate::building::block_port::BlockState;
use crate::combat::drop_container::DroppedItemContainer;
use crate::privilege::{DecayState, Privilege};
use crate::probe::V;
use crate::stability::Stability;

/// field: BuildingBlock.lastGrade
/// field: BuildingBlock.lastModelState
/// field: BuildingBlock.lastSkinID
crate::comp_fields!(BlockState {
    "lastGrade": i32 => |s| s.last_grade;
    "lastModelState": u64 => |s| s.last_model_state;
    "lastSkinID": u64 => |s| s.last_skin_id;
});

/// field: BuildingBlock.<modelState>k__BackingField
crate::comp_fields!(Block {
    "<modelState>k__BackingField": u64 => |b| b.model_state;
});

/// field: BuildingBlock.<customColour>k__BackingField
crate::part_fields!(Block {
    "<customColour>k__BackingField" => |b| b.custom_colour;
});

/// field: BuildingPrivlidge.cachedGroupUpkeepMultiplier
/// field: BuildingPrivlidge.cachedGroupAuthCount
/// field: BuildingPrivlidge.cachedProtectedMinutes
/// field: BuildingPrivlidge.nextProtectedCalcTime
crate::comp_fields!(Privilege {
    "cachedGroupUpkeepMultiplier": f32 => |p| p.group_multiplier;
    "cachedGroupAuthCount": i32 => |p| p.group_auth_count;
    "cachedProtectedMinutes": f32 => |p| p.protected_minutes;
    "nextProtectedCalcTime": f32 => |p| p.next_protected_calc;
});

/// field: DecayEntity.lastDecayTick
/// field: DecayEntity.decayVariance
crate::comp_fields!(DecayState {
    "lastDecayTick": f32 => |d| d.last_decay_tick;
    "decayVariance": f32 => |d| d.variance;
});

/// field: DecayEntity.timePlaced
crate::comp_fields!(Decay {
    "timePlaced": f32 => |d| d.time_placed;
});

/// field: StabilityEntity.stabilityUpdateDepth
/// field: StabilityEntity.dirty
/// field: StabilityEntity.stabilityStrikes
crate::comp_fields!(Stability {
    "stabilityUpdateDepth": i32 => |s| s.update_depth;
    "dirty": bool => |s| s.dirty;
    "stabilityStrikes": i32 => |s| s.strikes;
});

/// field: DroppedItemContainer._playerName
inventory::submit! {
    crate::watch::Field {
        path: "_playerName",
        read: |w, e| w.get::<DroppedItemContainer>(e).map(|d| d.player_name.as_deref().map_or(V::Null, V::from)),
        set: Some(|w, e, v| {
            let name = match v {
                serde_json::Value::Null => None,
                v => Some(<String as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?),
            };
            w.get_mut::<DroppedItemContainer>(e).ok_or(crate::vector::fields::UNMODELLED)?.player_name = name;
            Ok(())
        }),
    }
}
