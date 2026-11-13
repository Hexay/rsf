//! The power plant's fuse decay: PowergridManager.ServerFuseDeteriorationTick over the inserted
//! fuses, PowergridFuseBox.Server_DeteriorateFuse on each (rsf_io::powergrid arithmetic).

use bevy_ecs::prelude::*;
use rsf_io::powergrid::{self as pg, GridConvars};

use crate::deployable::ctx::{self, Args};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

/// The fuse `uid` in `e`'s inventory: `(condition, info.condition.max, position)` while it
/// counts (`Server_IsActiveFuse`: the box alive, the item there and with a condition).
fn active(world: &World, e: Entity, uid: u64) -> Option<(f32, f32, i32)> {
    let item = world.get::<LootInventory>(e)?.0.items.iter().find(|i| i.uid == uid)?;
    let (cond, _) = item.condition?;
    let max = world.resource::<ItemDefinitions>().get(item.itemid).map_or(0.0, |d| d.condition_max);
    Some((cond, max, item.position))
}

/// port: PowergridManager.ServerFuseDeteriorationTick — the `fuseFullDecayCount` worst fuses at
/// the full rate, the rest at their slow fraction, all × the population scale, last fuse first.
#[crate::probe::hit]
pub fn deterioration_tick(world: &mut World) {
    let now = crate::determinism::start::time(world);
    let Some((fuses, last, c)) = super::grid::take_tick(world, now) else { return };
    if !c.enabled || c.fuse_lifespan <= 0.0 {
        return;
    }
    let conds: Vec<Option<f32>> = fuses.iter().map(|&(e, uid)| active(world, e, uid).map(|a| a.0)).collect();
    let full = pg::full_decay_fuses(&conds, &c);
    let pop = pg::pop_decay_rate_scale(crate::admin::active_players(world).len() as i32, &c);
    for (i, &(e, uid)) in fuses.iter().enumerate().rev() {
        if active(world, e, uid).is_none() {
            continue;
        }
        let scale = if full.contains(&i) { 1.0 } else { pg::slow_decay_rate_scale(uid, &c) };
        deteriorate_fuse(world, e, uid, now - last, scale * pop, &c);
    }
}

/// port: PowergridFuseBox.Server_DeteriorateFuse — `LoseCondition(max / lifespan × scale × dt)`;
/// a broken fuse is announced (`Client_FuseExpended`).
#[crate::probe::hit]
fn deteriorate_fuse(world: &mut World, e: Entity, uid: u64, dt: f32, scale: f32, c: &GridConvars) {
    let Some((_, max, position)) = active(world, e, uid) else { return };
    let slots = world.get::<LootInventory>(e).map_or(0, |i| i.0.capacity);
    if position < 0 || position >= slots {
        return;
    }
    let Some(loss) = pg::fuse_condition_loss(max, scale, dt, c) else { return };
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let Some(item) = inv.0.items.iter_mut().find(|i| i.uid == uid) else { return };
    let (dirty, broke) = item.lose_condition(loss);
    if dirty {
        inv.0.dirty = true;
    }
    if broke {
        // TODO: Item.Drop at the box's front (0.5 m out, 2 m/s forward); the fuse stays in its slot
        tracing::warn!("powergrid: fuse {uid} broke; its drop is not ported");
        ctx::rpc_group(world, e, "Client_FuseExpended", Args::new().i32(position));
    }
}
