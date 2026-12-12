//! `other` group, area world (SpawnGroup, NPCSpawner, Climate, ServerOcclusion, NetworkVisibilityGrid, ServerMgr,
//! CargoShip, PuzzleReset, BaseMission, managers and singletons): hand field entries (research/emit/FIELDS.md).
//! Owner: fields-small.
#![allow(unused_doc_comments)]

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
