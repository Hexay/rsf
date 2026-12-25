//! A walking scientist opens the NPC-openable doors around it (`RustNavMeshAgent.TryOpenDoors`).

use bevy_ecs::prelude::*;
use rsf_deploy::doors::npc_trigger;
use rsf_unity::arr::distance;

use crate::base::door_model::{DoorState, with_door};
use crate::entity::{Networkable, Transform};
use crate::math::cast::f32_i32;
use crate::probe::V;

/// `AI.npc_door_trigger_size`.
const TRIGGER_SIZE: f32 = 1.5;
/// `NPCDoorTriggerBox.AllDoors`' cell size.
const CELL: f32 = 32.0;

crate::probe::inventory::submit! {
    crate::watch::Static { path: "ConVar.AI.npc_door_trigger_size", read: |_| V::F32(TRIGGER_SIZE), set: None }
}

fn cell(p: [f32; 3]) -> (i32, i32) {
    (f32_i32((p[0] / CELL).floor()), f32_i32((p[2] / CELL).floor()))
}

fn at(t: &Transform) -> [f32; 3] {
    [t.position.x, t.position.y, t.position.z]
}

/// `NPCDoorTriggerBox.AllDoors.GetNeighboors`: the 3x3 cells round `p`, x-major.
/// TODO(exact): doors of one cell come by net id, vanilla's by `HashSet` slot.
fn neighbours(world: &mut World, p: [f32; 3]) -> Vec<Entity> {
    let (x, z) = cell(p);
    let mut near: Vec<((i32, i32), u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &Transform, &DoorState), (), _>(world, |q, world| {
        let doors = q.iter(world).filter(|(.., s)| s.can_npc_open).map(|(d, n, t, _)| (cell(at(t)), n.id.0, d));
        doors.filter(|((cx, cz), ..)| (x - 1..=x + 1).contains(cx) && (z - 1..=z + 1).contains(cz)).collect()
    });
    near.sort_unstable_by_key(|d| (d.0, d.1));
    near.into_iter().map(|d| d.2).collect()
}

/// port: Rust.Ai.Gen2.RustNavMeshAgent.TryOpenDoors
#[crate::probe::port(this = e, vector = skip("brain/vector_invoke.rs"))]
pub fn try_open_doors(world: &mut World, e: Entity, can_open_doors: bool) -> bool {
    let Some(p) = world.get::<Transform>(e).map(at).filter(|_| can_open_doors) else { return false };
    let mut opened = false;
    for door in neighbours(world, p) {
        opened |= try_open_door_for(world, door, e);
    }
    opened
}

/// port: NPCDoorTriggerBox.TryOpenDoorFor
#[crate::probe::port(this = door)]
pub fn try_open_door_for(world: &mut World, door: Entity, entity: Entity) -> bool {
    let place = |e: Entity| world.get::<Transform>(e).map(at);
    let (Some(p), Some(d)) = (place(entity), place(door)) else { return false };
    let dist = distance(p, d);
    // vanilla tests this last; first here, it saves building every far door's model
    if dist > TRIGGER_SIZE * 2.0 {
        return false;
    }
    let mut opened = false;
    with_door(world, door, |env, d| opened = npc_trigger::try_open_door_for(env, d, dist, TRIGGER_SIZE));
    opened
}
