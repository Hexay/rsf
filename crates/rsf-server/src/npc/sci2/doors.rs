//! A walking scientist opens the NPC-openable doors around it (`RustNavMeshAgent.TryOpenDoors`).

use bevy_ecs::prelude::*;
use rsf_deploy::doors::npc_trigger::try_open_door_for;
use rsf_unity::arr::distance;

use crate::base::door_model::{DoorState, with_door};
use crate::entity::{Networkable, Transform};

/// `AI.npc_door_trigger_size`.
const TRIGGER_SIZE: f32 = 1.5;
/// `NPCDoorTriggerBox.AllDoors`' cell size.
const CELL: f32 = 32.0;

fn cell(p: [f32; 3]) -> (i32, i32) {
    ((p[0] / CELL).floor() as i32, (p[2] / CELL).floor() as i32)
}

fn at(t: &Transform) -> [f32; 3] {
    [t.position.x, t.position.y, t.position.z]
}

/// port: Rust.Ai.Gen2.RustNavMeshAgent.TryOpenDoors
/// `AllDoors.GetNeighboors` in cell order. TODO(exact): doors of one cell come by net id, vanilla's by `HashSet` slot.
#[crate::probe::hit]
pub fn try_open_doors(world: &mut World, e: Entity) {
    let Some(p) = world.get::<Transform>(e).map(at) else { return };
    let mut near: Vec<((i32, i32), u64, Entity, f32)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &Transform, &DoorState), (), _>(world, |q, world| {
        let doors = q.iter(world).filter(|(.., s)| s.can_npc_open);
        doors.map(|(d, n, t, _)| (cell(at(t)), n.id.0, d, distance(p, at(t)))).filter(|d| d.3 <= TRIGGER_SIZE * 2.0).collect()
    });
    near.sort_unstable_by_key(|d| (d.0, d.1));
    for (_, _, door, dist) in near {
        with_door(world, door, |env, d| {
            try_open_door_for(env, d, dist, TRIGGER_SIZE);
        });
    }
}
