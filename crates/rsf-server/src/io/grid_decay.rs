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
    let loss = crate::plugins::item_hooks::lose_condition(world, e, uid, loss);
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let Some(item) = inv.0.items.iter_mut().find(|i| i.uid == uid) else { return };
    let (dirty, broke) = item.lose_condition(loss);
    if dirty {
        inv.0.dirty = true;
    }
    if broke {
        drop_fuse(world, e, uid);
        ctx::rpc_group(world, e, "Client_FuseExpended", Args::new().i32(position));
    }
}

/// `item.Drop(position + forward × 0.5, GetInheritedDropVelocity() + forward × 2)`: a box has no
/// moving parent, so the inherited part is zero.
fn drop_fuse(world: &mut World, e: Entity, uid: u64) {
    let tf = world.get::<crate::entity::Transform>(e).copied().unwrap_or_default();
    let fwd = crate::building::geom::rot(crate::building::geom::euler(tf.rotation.into()), rsf_physics::v3(0.0, 0.0, 1.0));
    let Some(item) = world.get_mut::<LootInventory>(e).and_then(|mut i| i.0.remove(uid)) else { return };
    crate::loot::container_io::on_fuse_added_or_removed(world, e);
    let pos = rsf_physics::Vec3::from(tf.position) + fwd * 0.5;
    crate::entity::world_item::drop_moving(world, item, pos.into(), fwd * 2.0);
}
