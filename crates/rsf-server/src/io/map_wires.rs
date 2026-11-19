//! A fresh world's map IO entities (`entity::map_spawn`): the scene-authored wires, then each
//! node's `PostMapEntitySpawn` → `Init`.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::spawn::IoProto;
use super::{IoState, with_io};

/// The scene's wires `(from, output slot, to, input slot)` between spawned nodes; returns how
/// many linked (both ends ported nodes, slots in range).
pub fn wire_map(world: &mut World, wires: &[(u64, usize, u64, i32)]) -> usize {
    let linked: Vec<(u64, usize, u64)> = with_io(world, |io| {
        let mut linked = Vec::new();
        for &(from, slot, to, to_slot) in wires {
            let (Some(f), Some(t)) = (io.nodes.get(&from), io.nodes.get(&to)) else { continue };
            if slot >= f.outputs.len() || to_slot < 0 || to_slot as usize >= t.inputs.len() {
                continue;
            }
            let o = &mut io.m(from).outputs[slot];
            (o.connected, o.connected_to_slot) = (Some(to), to_slot);
            let i = &mut io.m(to).inputs[to_slot as usize];
            (i.connected, i.connected_to_slot) = (Some(from), slot as i32);
            linked.push((from, slot, to));
        }
        linked
    });
    for &(from, slot, to) in &linked {
        let Some(e) = world.resource::<IoState>().ents.get(&from).copied() else { continue };
        if let Some(mut p) = world.get_mut::<IoProto>(e) {
            if p.1.len() <= slot {
                p.1.resize(slot + 1, None);
            }
            p.1[slot] = Some(to);
        }
    }
    linked.len()
}

/// port: IOEntity.PostMapEntitySpawn → Init (as `spawn::post_server_load`'s per-node pass).
#[crate::probe::hit]
pub fn post_map_entity_spawn(world: &mut World, e: Entity) {
    let Some(id) = super::node_id(world, e) else { return };
    if world.resource::<IoState>().io.nodes.get(&id).is_some_and(|n| n.ty == "Door") {
        return;
    }
    with_io(world, |io| rsf_io::conn::init(io, id));
    super::door::setup_initial_door_connection(world, e, id);
    if matches!(world.resource::<IoState>().io.nodes.get(&id).map(|n| &n.kind), Some(Kind::AutoTurret(_))) {
        super::turret::add_nearby_turrets(world, id);
    }
}
