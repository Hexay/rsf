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
pub fn fuel_amount(world: &World, e: Entity) -> i32 {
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
    use_slot0(world, e, n);
    let a = fuel_amount(world, e);
    rsf_io::fog::set_fuel(&mut world.resource_mut::<IoState>().io, id, a);
}

/// `inventory.GetSlot(0).UseItem(n)` (a fuel slot the graph burnt from).
pub fn use_slot0(world: &mut World, e: Entity, n: i32) {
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

/// Every machine's PostServerLoad (`rsf_io::fog::post_server_load`) on its fuel as loaded; not in
/// a replayed window (`persist::live_snapshot`).
pub fn post_server_load(world: &mut World) {
    if crate::persist::live_snapshot(world) {
        return;
    }
    poll(world);
    let ids: Vec<u64> = world.resource::<IoState>().io.nodes.values().filter(|n| matches!(n.kind, Kind::Fog(_))).map(|n| n.id).collect();
    for id in ids {
        super::queues::with_env(world, |io, env| rsf_io::fog::post_server_load(io, env, id));
    }
}

/// fogmachine.prefab's `MotionTrigger` (local z 3) SphereCollider radius 3 and its TriggerBase
/// `interestLayers` (Player Server); client bundles of 26139947. SnowMachine has none.
const MOTION_CENTER_Z: f32 = 3.0;
const MOTION_RADIUS: f32 = 3.0;
const MOTION_LAYERS: i32 = 131_072;

/// port: FogMachine.CheckTrigger's loop — the trigger's contents taken when it runs; GetCachedTc's
/// 3 s cache is not kept (the same cupboard unless one comes or goes within it).
#[crate::probe::hit]
pub fn motion_sees(world: &World, ents: &std::collections::BTreeMap<u64, Entity>, id: u64) -> bool {
    let Some(&e) = ents.get(&id) else { return false };
    if !ctx::is(world, e, "FogMachine") || ctx::is(world, e, "SnowMachine") {
        return false;
    }
    let Some(p) = crate::entity::bounds::position(world, e) else { return false };
    let center = p + crate::entity::bounds::rotation_of(world, e).rotate(rsf_physics::v3(0.0, 0.0, MOTION_CENTER_Z));
    let volume = rsf_physics::Volume::Sphere { center, radius: MOTION_RADIUS };
    let mut inside = world.resource::<crate::physics::Physics>().world.overlap_owners(&volume, &rsf_physics::QueryFilter::mask(MOTION_LAYERS));
    inside.sort_unstable();
    inside.dedup();
    if inside.is_empty() {
        return false;
    }
    let tc = crate::privilege::decay::entity_privilege(world, e);
    let target = p + rsf_physics::v3(0.0, 0.1, 0.0);
    let index = &world.resource::<crate::entity::NetIndex>().0;
    inside.iter().filter_map(|i| index.get(&crate::entity::NetId(*i)).copied()).any(|pe| {
        let Some(pl) = world.get::<crate::entity::player::Player>(pe) else { return false };
        let awake = pl.flags & crate::entity::player::flags::SLEEPING == 0 && !crate::combat::state::is_dead(world, pe);
        let authed = tc.and_then(|tc| world.get::<crate::privilege::cupboard::Privilege>(tc)).is_some_and(|p| p.is_authed(pl.userid));
        awake && !authed && crate::entity::guards::can_see(world, pe, crate::entity::bounds::eyes_position(world, pe), target)
    })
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
