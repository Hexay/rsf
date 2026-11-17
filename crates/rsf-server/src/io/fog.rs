//! FogMachine / SnowMachine's host side: the fuel slot (`rsf_io::fog` mirrors its amount, polled
//! per frame), burnt fuel, `HasJuice` (R5) on closing the panel, and the RPCs' switch.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::{IoState, node_id, with_io};
use crate::base::flags::RESERVED5;
use crate::deployable::ctx;
use crate::loot::LootInventory;

/// port: FogMachine.GetFuelAmount — slot 0's amount, 0 when empty.
#[crate::probe::hit]
fn fuel_amount(world: &World, e: Entity) -> i32 {
    world.get::<LootInventory>(e).and_then(|inv| inv.0.slot(0).map(|i| inv.0.items[i].amount)).filter(|&a| a >= 1).unwrap_or(0)
}

/// Each machine's slot 0 into its node.
pub fn poll(world: &mut World) {
    let list: Vec<(u64, Entity)> = {
        let s = world.resource::<IoState>();
        s.io.nodes.values().filter(|n| matches!(n.kind, Kind::Fog(_))).filter_map(|n| Some((n.id, *s.ents.get(&n.id)?))).collect()
    };
    for (id, e) in list {
        let a = fuel_amount(world, e);
        rsf_io::fog::set_fuel(&mut world.resource_mut::<IoState>().io, id, a);
    }
}

/// port: FogMachine.UseFuel's `slot.UseItem(num)` (the graph burnt it).
#[crate::probe::hit]
pub fn use_fuel(world: &mut World, e: Entity, id: u64) {
    let n = rsf_io::fog::take_used(&mut world.resource_mut::<IoState>().io, id);
    let Some(uid) = world.get::<LootInventory>(e).and_then(|inv| inv.0.slot(0).map(|i| inv.0.items[i].uid)) else { return };
    let n = crate::plugins::item_hooks::item_use_in(world, e, uid, n);
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    let Some(i) = inv.0.find(uid) else { return };
    let gone = crate::item::take::use_item(&mut inv.0.items[i], n);
    inv.0.dirty = true;
    super::fuse::mark_looters(world, e);
    if gone {
        crate::item::removes::queue_loot(world, e, uid);
    }
    let a = fuel_amount(world, e);
    rsf_io::fog::set_fuel(&mut world.resource_mut::<IoState>().io, id, a);
}

/// port: FogMachine.PlayerStoppedLooting — R5 = HasFuel, before the base's close.
#[crate::probe::hit]
pub fn player_stopped_looting(world: &mut World, e: Entity) {
    if world.get::<LootInventory>(e).is_none() || node_id(world, e).is_none_or(|id| !matches!(world.resource::<IoState>().io.nodes.get(&id).map(|n| &n.kind), Some(Kind::Fog(_)))) {
        return;
    }
    let fuel = fuel_amount(world, e) >= 1;
    if ctx::set_local(world, e, RESERVED5, fuel) {
        ctx::update(world, e);
    }
}

/// SetFogOn / SetFogOff's body once allowed: the graph's switch with the fuel as it is now.
pub fn switch(world: &mut World, e: Entity, on: bool) {
    let Some(id) = node_id(world, e) else { return };
    let a = fuel_amount(world, e);
    with_io(world, |io| {
        rsf_io::fog::set_fuel(io, id, a);
        rsf_io::fog::switch(io, id, on);
    });
}
