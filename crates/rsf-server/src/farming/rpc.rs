//! The growables' and planters' server RPCs (guards: `deployable::on_rpc`, from surface.json).

use bevy_ecs::prelude::*;

use super::{Farming, net_id, with_farm};
use crate::deployable::ctx::{self, Args, Rpc};
use crate::entity::rpc_server::RpcError;

/// `RPC_RequestQualityUpdate`.
pub const RPC_REQUEST_QUALITY_UPDATE: u32 = 232_075_937;

fn farm_target(world: &World, rpc: &Rpc) -> Option<u64> {
    let id = net_id(world, rpc.target)?;
    world.get_resource::<Farming>()?.0.growables.contains_key(&id).then_some(id)
}

/// `this`, after its planter's other plants for the `*All` RPCs (`GetParentEntity().children`).
fn targets(world: &mut World, id: u64, all: bool) -> Vec<u64> {
    let mut v = if all { with_farm(world, |fm, _| rsf_farm::harvest::siblings(fm, id)).unwrap_or_default() } else { Vec::new() };
    v.push(id);
    v
}

/// A growable RPC's action.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Act {
    PickFruit,
    EatFruit,
    TakeClone,
    RemoveDying,
}

/// The guarded RPCs: the single ones through their Harmony gate (AutoPlant-style prefixes call
/// the `*All` ones instead).
pub fn on_rpc(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let Some(id) = farm_target(world, rpc) else {
        rpc.reject("not a farm growable");
        return Ok(());
    };
    let act = match rpc.key {
        k if k.contains("TakeClone") => Act::TakeClone,
        k if k.contains("RemoveDying") => Act::RemoveDying,
        k if k.ends_with("RPC_EatFruit") => Act::EatFruit,
        _ => Act::PickFruit,
    };
    if rpc.key.ends_with("All") {
        run(world, id, rpc.player, act, true);
    } else {
        crate::plugins::route_entity::growable(world, rpc.target, rpc.player, act, |w| run(w, id, rpc.player, act, false));
    }
    Ok(())
}

/// [`run`] on entity `e`, a plugin's own call.
pub fn run_unrouted(world: &mut World, e: Entity, player: Entity, act: Act, all: bool) {
    let id = net_id(world, e).filter(|id| world.get_resource::<Farming>().is_some_and(|f| f.0.growables.contains_key(id)));
    if let Some(id) = id {
        run(world, id, player, act, all);
    }
}

fn run(world: &mut World, id: u64, player: Entity, act: Act, all: bool) {
    match act {
        Act::RemoveDying => remove_dying(world, id, player, all),
        _ => harvest(world, id, player, act, all),
    }
}

/// port: GrowableEntity.RPC_PickFruit /
/// RPC_TakeCloneAll
/// port: GrowableEntity.RPC_EatFruit
/// port: GrowableEntity.RPC_PickFruitAll
/// port: GrowableEntity.RPC_TakeClone
#[crate::probe::hit]
fn harvest(world: &mut World, id: u64, by: Entity, act: Act, all: bool) {
    let player = by.to_bits();
    let clone = act == Act::TakeClone;
    let eat = act == Act::EatFruit;
    for g in targets(world, id, all) {
        if !clone && gather_hooked(world, g, by, eat) {
            continue;
        }
        with_farm(world, |fm, env| {
            if !fm.growables.get(&g).is_some_and(|x| !x.freed) {
                return;
            }
            if clone {
                rsf_farm::harvest::take_clones(fm, env, g, player);
            } else {
                rsf_farm::harvest::pick_fruit(fm, env, g, Some(player), eat);
            }
        });
    }
}

/// OnGrowableGather at PickFruit's start, past `CanPick`; true = a plugin skipped it.
fn gather_hooked(world: &mut World, g: u64, player: Entity, eat: bool) -> bool {
    if !rsf_plugins::subscribed(rsf_plugins::Hook::OnGrowableGather) {
        return false;
    }
    let pickable = world
        .get_resource::<Farming>()
        .is_some_and(|f| f.0.growables.get(&g).is_some_and(|x| !x.freed) && rsf_farm::harvest::can_pick(&f.0, g));
    let Some(e) = super::entity_of(world, g).filter(|_| pickable) else { return false };
    crate::plugins::spawn_hooks::growable_gather(world, e, player, eat)
}

/// port: GrowableEntity.RPC_RemoveDying
/// port: GrowableEntity.RPC_RemoveDyingAll
#[crate::probe::hit]
fn remove_dying(world: &mut World, id: u64, by: Entity, all: bool) {
    let player = by.to_bits();
    for g in targets(world, id, all) {
        with_farm(world, |fm, env| {
            if fm.growables.get(&g).is_some_and(|x| !x.freed) {
                rsf_farm::harvest::remove_dying(fm, env, g, Some(player));
            }
        });
    }
}

/// port: PlanterBox.RPC_RequestSaturationUpdate — `RPC_ReceiveSaturationUpdate(soilSaturation)`
/// to the asker.
#[crate::probe::hit]
pub fn request_saturation(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let id = net_id(world, rpc.target);
    let s = world
        .get_resource::<Farming>()
        .and_then(|f| f.0.planters.get(&id?))
        .map_or(0, |p| p.soil_saturation);
    ctx::rpc_player(world, rpc.target, rpc.player, "RPC_ReceiveSaturationUpdate", Args::new().i32(s));
    Ok(())
}

/// port: GrowableEntity.RPC_RequestQualityUpdate — `MaxDistance(3)`; the qualities to the asker.
/// `false` when the target is no growable.
#[crate::probe::hit]
pub fn request_quality_update(world: &mut World, player: Entity, target: Entity) -> bool {
    let Some(q) = net_id(world, target).and_then(|id| super::save::qualities(world, id)) else { return false };
    if !crate::rpc_surface::guards::test(world, player, target, RPC_REQUEST_QUALITY_UPDATE, crate::rpc_surface::Guard::distance(3.0)) {
        return true;
    }
    let (Some(conn), Some(id)) = (
        world.get::<crate::entity::player::Player>(player).and_then(|p| p.owner),
        world.get::<crate::entity::Networkable>(target).map(|n| n.id),
    ) else {
        return true;
    };
    let name = world.resource::<crate::truth::StringPool>().get("RPC_ReceiveQualityUpdate");
    let args = rsf_proto::Message::to_bytes(&q).unwrap_or_default();
    crate::entity::rpc::client_rpc(&mut world.resource_mut::<crate::net::Outbox>(), conn, id, name, args);
    true
}
