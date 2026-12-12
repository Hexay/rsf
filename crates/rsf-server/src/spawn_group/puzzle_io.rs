//! DoReset's IO half: the carrier's own circuit and the IO roots at `resetPositions`, each reset
//! down its outputs once per frame (`ResetIOEntRecursive`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use crate::io::{IoState, node_id, with_io};
use crate::math::Vec3;

/// `Vis.Entities` mask of DoReset's `resetPositions` query.
const RESET_MASK: i32 = 1_235_288_065;

/// `IOEntity.lastResetIndex` per node.
#[derive(Resource, Debug, Default)]
struct LastReset(HashMap<u64, u64>);

/// `lastResetIndex` of the IOEntity with net id `id`: 0 until a reset reaches it.
pub(crate) fn last_reset(world: &World, id: u64) -> u64 {
    world.get_resource::<LastReset>().and_then(|l| l.0.get(&id).copied()).unwrap_or(0)
}

pub(crate) fn set_last_reset(world: &mut World, id: u64, index: u64) {
    world.get_resource_or_init::<LastReset>().0.insert(id, index);
}

/// port: PuzzleReset.ResetIOEntRecursive
#[crate::probe::hit]
fn reset_recursive(io: &mut rsf_io::graph::Io, last: &mut HashMap<u64, u64>, id: u64, index: u64) {
    if last.get(&id) == Some(&index) || !io.nodes.contains_key(&id) {
        return;
    }
    last.insert(id, index);
    rsf_io::virt::reset_io_state(io, id);
    let outs: Vec<u64> = io.n(id).outputs.iter().filter_map(|s| s.connected).filter(|&c| c != id).collect();
    for c in outs {
        reset_recursive(io, last, c, index);
    }
}

fn reset_root(world: &mut World, id: u64) {
    let index = world.resource::<crate::sim::SimTime>().frame;
    let mut last = world.remove_resource::<LastReset>().unwrap_or_default();
    with_io(world, |io| {
        reset_recursive(io, &mut last.0, id, index);
        rsf_io::base::mark_dirty(io, id);
    });
    world.insert_resource(last);
}

/// DoReset's `GetComponent<IOEntity>` reset, then each `resetPositions` point's root server IO
/// entities within 0.5 m.
pub fn reset_io(world: &mut World, carrier: Option<Entity>, points: &[Vec3]) {
    if let Some(id) = carrier.and_then(|e| node_id(world, e)) {
        reset_root(world, id);
    }
    for &p in points {
        let found: Vec<u64> = {
            let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return };
            let ents = crate::building::vis::entities(world, phys, p.into(), 0.5, RESET_MASK);
            let is_root = |e: Entity| world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.parent.as_ref()).is_none_or(|p| p.uid.0 == 0);
            ents.into_iter().filter(|&e| is_root(e)).filter_map(|e| node_id(world, e)).collect()
        };
        for id in found {
            if world.get_resource::<IoState>().is_some_and(|s| s.io.nodes.contains_key(&id)) {
                reset_root(world, id);
            }
        }
    }
}
