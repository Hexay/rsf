//! `other` group, area building (Construction*, BuildingBlock, StabilityEntity, BuildingPrivlidge, Workbench, Socket_*):
//! hand field entries (research/emit/FIELDS.md). Owner: fields-small.
#![allow(unused_doc_comments)]

use crate::building::block::Block;
use crate::building::block_port::BlockState;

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
