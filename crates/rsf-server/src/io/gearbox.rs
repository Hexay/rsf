//! The GearBox's (ItemRestrictedWheelSwitch) sync vars: PassthroughItemId, rotateProgress,
//! outputtedPower (weaver ids 0–2). The class's `AutoSaveSyncVars` writes none, so all three are
//! network-only (`sync_vars::NetOnly`); the graph's `GearBox` holds them.

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::IoState;
use crate::entity::sync_vars::{self, NetOnly};

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 12).then(|| vec![0..4, 4..8, 8..12])
}

pub struct Dirty {
    e: Entity,
    synced: u8,
    bytes: Vec<u8>,
}

/// The gearboxes whose vars the last graph call queued, their marks cleared (`touched`: see flush.rs).
pub fn take_dirty(s: &mut IoState, touched: &[u64]) -> Vec<Dirty> {
    let mut out = Vec::new();
    let marked = |n: &rsf_io::graph::Node| matches!(&n.kind, Kind::FlowRestrictor { gear: Some(g), .. } if g.synced != 0);
    let ids: Vec<u64> = touched.iter().copied().filter(|id| s.io.nodes.get(id).is_some_and(marked)).collect();
    for id in ids {
        let Some(Kind::FlowRestrictor { gear: Some(g), .. }) = s.io.nodes.get_mut(&id).map(|n| &mut n.kind) else { continue };
        let synced = std::mem::take(&mut g.synced);
        let Some(&e) = s.ents.get(&id) else { continue };
        let bytes = [g.passthrough_item_id.to_le_bytes(), g.rotate_progress.to_le_bytes(), g.outputted_power.to_le_bytes()].concat();
        out.push(Dirty { e, synced, bytes });
    }
    out
}

/// port: ItemRestrictedWheelSwitch.set_rotateProgress (+ set_outputtedPower,
/// ItemBasedFlowRestrictor.set_PassthroughItemId) — the values, then each var's `QueueSyncVar`.
#[crate::probe::hit]
pub fn write_back(world: &mut World, dirty: Vec<Dirty>) {
    for d in dirty {
        let Ok(mut ent) = world.get_entity_mut(d.e) else { continue };
        ent.insert(NetOnly(d.bytes));
        for var in (0..3u8).filter(|v| d.synced & 1 << v != 0) {
            sync_vars::queue(world, d.e, var, layout);
        }
    }
}

/// `RefreshCurrentPassthroughItemId` on a gearbox: queued for the next flush when it changed.
pub fn set_passthrough_item_id(world: &mut World, id: u64, item: i32) {
    // a mutable borrow touches the node (flush.rs)
    let held = |s: &IoState| matches!(s.io.nodes.get(&id).map(|n| &n.kind), Some(Kind::FlowRestrictor { gear: Some(g), .. }) if g.passthrough_item_id == item);
    if world.get_resource::<IoState>().is_none_or(held) {
        return;
    }
    let Some(mut s) = world.get_resource_mut::<IoState>() else { return };
    let Some(Kind::FlowRestrictor { gear: Some(g), .. }) = s.io.nodes.get_mut(&id).map(|n| &mut n.kind) else { return };
    if g.passthrough_item_id != item {
        g.passthrough_item_id = item;
        g.synced |= 1;
    }
}
