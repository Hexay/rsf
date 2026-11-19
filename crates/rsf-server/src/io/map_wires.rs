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

/// `GamePhysics.OverlapSphere<T>` mask of MicrophoneStand.PostMapEntitySpawn (Deployed).
const DEPLOYED: i32 = 256;
const CHAIN_RADIUS: f32 = 128.0;

/// port: MicrophoneStand.PostMapEntitySpawn's chain (static stand, after SpawnChildEntity): every
/// ConnectedSpeaker within 128 m with no stand nearer, in overlap order, wired output 0 → input 0
/// from the mic IO onward (earlier wires are overwritten, never cleared). Gotcha: vanilla's order
/// is PhysX's overlap order; ours is rsf-physics'.
#[crate::probe::hit]
pub fn chain_speakers(world: &mut World, stand: Entity, mic_io: Entity) -> usize {
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return 0 };
    let near = |world: &World, at: crate::math::Vec3, ty: &str| {
        crate::building::vis::entities(world, phys, at.into(), CHAIN_RADIUS, DEPLOYED).into_iter().filter(|&x| crate::deployable::ctx::is(world, x, ty)).collect::<Vec<_>>()
    };
    let pos = |world: &World, e: Entity| world.get::<crate::entity::Transform>(e).map_or(crate::math::Vec3::default(), |t| t.position);
    let speakers = near(world, pos(world, stand), "ConnectedSpeaker");
    let mut chain = Vec::new();
    for s in speakers {
        let at = pos(world, s);
        let stands = near(world, at, "MicrophoneStand");
        let own = crate::entity::bounds::distance(world, stand, at.into());
        if stands.len() > 1 && stands.iter().any(|&o| crate::entity::bounds::distance(world, o, at.into()) < own) {
            continue;
        }
        chain.push(s);
    }
    let ids: Vec<u64> = std::iter::once(mic_io).chain(chain).filter_map(|e| super::node_id(world, e)).collect();
    tracing::debug!("map microphone stand: chain {ids:?}");
    let wires: Vec<(u64, usize, u64, i32)> = ids.windows(2).map(|w| (w[0], 0, w[1], 0)).collect();
    wire_map(world, &wires)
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
