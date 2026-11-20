//! WaterTreatmentWaterTank's Pressure sync var (weaver id 0, auto-saved): the graph's `Tank` holds
//! it, the entity's `baseEntity.syncVars` bytes carry it to the snapshot and the save.

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::IoState;
use crate::entity::sync_vars;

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
    for id in touched {
        let Some(Kind::Tank(x)) = s.io.nodes.get_mut(id).map(|n| &mut n.kind) else { continue };
        if !std::mem::take(&mut x.synced) {
            continue;
        }
        if let Some(&e) = s.ents.get(id) {
            out.push(Dirty { e, pressure: x.pressure });
        }
    }
    out
}

/// port: WaterTreatmentWaterTank.set_Pressure — the value into the auto-saved bytes (made on the
/// first write), then `QueueSyncVar`.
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
