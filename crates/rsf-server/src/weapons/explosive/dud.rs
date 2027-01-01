//! `DudTimedExplosive` (satchel, beancan): the dud roll at the fuse's end, the fizzled dud, and
//! picking one up (`RPC_Pickup`: relit half the time when stuck, else back to the inventory).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::{Explosive, fields, has_flag, set_flag, set_fuse};
use crate::entity::kill;
use crate::gather::give::{GiveReason, create, give_item};
use crate::rand;
use crate::truth::ItemDefinitions;
use crate::weapons::world_object::{Parented, flags};

/// `DudTimedExplosive.RPC_Pickup`.
pub const RPC_PICKUP: u32 = 2_436_818_324;
/// `Invoke(KillMessage, 1200)` of a dud.
const DUD_LIFETIME: f32 = 1200.0;

/// port: DudTimedExplosive.Explode — a live NPC creator's always explodes; else a dud
/// (`Random.Range(0, 1) < dudChance`) fizzles, anything else explodes (`TimedExplosive.Explode`).
#[crate::probe::hit]
pub fn explode(world: &mut World, e: Entity) {
    let chance = world.get::<Explosive>(e).map_or(0.0, |x| x.dud_chance);
    let is_dud = fields(world, e).is_some_and(|f| f.dud.is_some());
    if is_dud
        && !npc_thrown(world, e)
        && rand::range(world, "DudTimedExplosive.Explode", 0.0, 1.0) < chance
        && !crate::plugins::event_hooks::one(world, rsf_plugins::Hook::OnExplosiveDud, e)
    {
        return become_dud(world, e);
    }
    super::explode(world, e);
}

/// `creatorEntity.IsNpc`: animals (BaseNpc.IsNpc) never throw, so it is an NPCPlayer.
pub(super) fn npc_thrown(world: &World, e: Entity) -> bool {
    world.get::<Explosive>(e).and_then(|x| x.creator).is_some_and(|c| crate::npc::is(world, c))
}

/// port: DudTimedExplosive.BecomeDud — the wick out (On off), the fizzle effect on it, removed
/// after 1200 s. Its parents never move (no `syncPosition` parents yet), so it stays stuck.
#[crate::probe::hit]
pub fn become_dud(world: &mut World, e: Entity) {
    set_flag(world, e, flags::ON, false);
    if let Some(fx) = fields(world, e).and_then(|f| f.dud).and_then(|d| d.fizzle_effect) {
        crate::combat::effects::run_on(world, &fx, e, 0, PVec3::ZERO, PVec3::ZERO, 0, 0);
    }
    let now = crate::determinism::start::time(world);
    if let Some(mut x) = world.get_mut::<Explosive>(e) {
        x.kill_at = Some(now + DUD_LIFETIME);
    }
}

/// port: DudTimedExplosive.RPC_Pickup (guard `MaxDistance(3)`) — nothing while the wick burns;
/// stuck to something, half the time it relights (2.5–3 s); else `itemToGive` to the player
/// and `Kill()`. The coin is thrown whether or not it is stuck. No item ownership shares yet.
#[crate::probe::hit]
pub fn rpc_pickup(world: &mut World, player: Entity, e: Entity) {
    if !crate::rpc_surface::guards::test_named(world, player, e, "RPC_Pickup", crate::rpc_surface::Guard::distance(3.0)) {
        tracing::debug!(target: "rsf_server::validate", "RPC_Pickup: MaxDistance(3) failed");
        return;
    }
    if has_flag(world, e, flags::ON) {
        return;
    }
    let coin = rand::range(world, "DudTimedExplosive.RPC_Pickup", 0.0, 1.0);
    if coin >= 0.5 && world.get::<Parented>(e).is_some() {
        let fuse = rand::range(world, "DudTimedExplosive.RPC_Pickup", 2.5, 3.0);
        return set_fuse(world, e, fuse);
    }
    let Some(name) = fields(world, e).and_then(|f| f.dud).and_then(|d| d.item_to_give) else {
        return;
    };
    let Some(id) = world.resource::<ItemDefinitions>().by_name(&name).map(|d| d.itemid) else {
        return;
    };
    if let Some(item) = create(world, id, 1) {
        give_item(world, player, item, GiveReason::Generic);
    }
    kill::kill(world, e);
}
