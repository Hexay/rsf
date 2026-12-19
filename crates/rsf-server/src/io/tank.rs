//! WaterTreatmentWaterTank's Pressure sync var (weaver id 0, auto-saved): the graph's `Tank` holds
//! it, the entity's `baseEntity.syncVars` bytes carry it to the snapshot and the save.

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::IoState;
use crate::entity::sync_vars;

/// port: WaterTreatmentWaterTank.ServerInit — after IOEntity's (`io::spawn`): Pressure and the flow
/// rate zeroed, the broadcaster registered, the 5 s TickWaterPressure.
#[crate::probe::hit(vector = super::tank_vector::server_init)]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(id) = super::node_id(world, e).filter(|id| is_tank(world, *id)) else { return };
    set_pressure(world, e, 0.0);
    super::with_io(world, |io| rsf_io::tank::server_init(io, id));
    super::spawn_invokes::carry_tank(world, e, id);
}

/// port: WaterTreatmentWaterTank.DoServerDestroy — TickWaterPressure cancelled, the broadcaster's
/// CleanUp. Runs before IOEntity's (`io::spawn::on_kill`), which drops the node; neither touches
/// what the other does.
#[crate::probe::hit(vector = super::tank_vector::do_server_destroy)]
pub fn on_kill(world: &mut World, e: Entity) {
    if crate::deployable::ctx::is(world, e, "WaterTreatmentWaterTank") {
        destroy(world, e);
    }
}

pub(super) fn destroy(world: &mut World, e: Entity) {
    let Some(id) = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0) else { return };
    crate::entity::invoke_handler::cancel_invoke(world, e, super::spawn_invokes::TICK_PRESSURE);
    super::with_io(world, |io| rsf_io::tank::do_server_destroy(io, id));
}

pub(super) fn is_tank(world: &World, id: u64) -> bool {
    matches!(world.resource::<IoState>().io.nodes.get(&id).map(|n| &n.kind), Some(Kind::Tank(_)))
}

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

/// port: WaterTreatmentWaterTank.AutoLoadSyncVars — the saved Pressure (ServerInit zeroes it, a
/// change that queues the var).
#[crate::probe::hit]
pub fn saved_pressure(world: &World, e: Entity) -> f32 {
    sync_vars::bytes(world, e).and_then(|b| b.get(0..4)).map_or(0.0, |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub struct Dirty {
    e: Entity,
    pressure: f32,
}

/// The tanks whose Pressure the last graph call queued, their marks cleared (`touched`: see flush.rs).
pub fn take_dirty(s: &mut IoState, touched: &[u64]) -> Vec<Dirty> {
    let mut out = Vec::new();
    // get_mut re-marks a node touched, so only borrow the synced ones (else touched never drains)
    let ids: Vec<u64> = touched.iter().copied().filter(|id| matches!(s.io.nodes.get(id).map(|n| &n.kind), Some(Kind::Tank(x)) if x.synced)).collect();
    for id in ids {
        let Some(Kind::Tank(x)) = s.io.nodes.get_mut(&id).map(|n| &mut n.kind) else { continue };
        if !std::mem::take(&mut x.synced) {
            continue;
        }
        if let Some(&e) = s.ents.get(&id) {
            out.push(Dirty { e, pressure: x.pressure });
        }
    }
    out
}

/// port: WaterTreatmentWaterTank.set_Pressure — from the host: the node's Pressure (rsf-io
/// `Tank::set_pressure` inside the graph), the sync var at the flush ([`write_back`]).
#[crate::probe::hit(vector = super::tank_vector::set_pressure)]
pub fn set_pressure(world: &mut World, e: Entity, value: f32) {
    let Some(id) = super::node_id(world, e).filter(|id| is_tank(world, *id)) else { return };
    super::with_io(world, |io| rsf_io::tank::set_pressure(io, id, value));
}

/// The Pressure a graph call set into the auto-saved bytes (made on the first write), then
/// `QueueSyncVar`.
/// port: WaterTreatmentWaterTank.WriteAutoSaveSyncVars
#[crate::probe::hit]
pub fn write_back(world: &mut World, dirty: Vec<Dirty>) {
    for d in dirty {
        let Ok(mut ent) = world.get_entity_mut(d.e) else { continue };
        let Some(mut rec) = ent.get_mut::<crate::entity::saved::Restored>() else { continue };
        let Some(base) = rec.0.base_entity.as_deref_mut() else { continue };
        let b = base.sync_vars.get_or_insert_with(|| vec![0; 4]);
        b.resize(b.len().max(4), 0);
        b[0..4].copy_from_slice(&d.pressure.to_le_bytes());
        sync_vars::queue(world, d.e, 0, layout);
    }
}
