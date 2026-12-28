//! Item actions a held item or the player sends that no other family takes: eating a held food
//! (`Food.Consume`), throwing a melee weapon as an entity (`BaseMelee.CLEntityThrow`), throwing
//! a vessel's liquid (`BaseLiquidVessel.ThrowContents`), drinking from the world
//! (`BasePlayer.SV_Drink`) or a water barrel (`LiquidContainer.SVDrink`). Guards are the declarations' (`rpc_surface`).

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use crate::entity::attack::{has_attack_cooldown, start_attack_cooldown};
use crate::entity::held::{Held, owner_player};
use crate::entity::rpc_server::RpcError;
use crate::rpc_surface::dispatch::{conditions, decl_for};

const RPCS: [&str; 5] = [
    "Food.Consume",
    "BaseMelee.CLEntityThrow",
    "BaseLiquidVessel.ThrowContents",
    "BasePlayer.SV_Drink",
    "LiquidContainer.SVDrink",
];

/// `false` when `msg` is none of [`RPCS`] on `target`.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = decl_for(world, target, msg.name_id).filter(|d| RPCS.contains(&d.key)) else {
        return Ok(false);
    };
    if !conditions(world, player, target, decl, msg)? {
        return Ok(true);
    }
    match decl.key {
        "Food.Consume" => food_consume(world, target),
        "BaseMelee.CLEntityThrow" => crate::weapons::throw::cl_entity_throw(world, player, target, &msg.args)?,
        "BaseLiquidVessel.ThrowContents" => crate::liquid::throw::throw_contents(world, target),
        "LiquidContainer.SVDrink" => crate::liquid::water::sv_drink_container(world, player, target),
        _ => crate::liquid::water::sv_drink(world, player, target, &msg.args)?,
    }
    Ok(true)
}

/// port: Food.Consume — the attack clock first (`repeatDelay / 2`), then the item's
/// `ItemModConsume.DoAction` for its owner, without `CanDoAction`.
#[crate::probe::hit]
fn food_consume(world: &mut World, food: Entity) {
    if has_attack_cooldown(world, food) {
        return;
    }
    let owner = owner_player(world, food);
    let repeat = crate::deployable::ctx::prefab(world, food)
        .and_then(|p| p.fields.melee.as_ref().map(|m| m.repeat_delay))
        .unwrap_or(0.0);
    start_attack_cooldown(world, food, owner, repeat / 2.0);
    let (Some(owner), Some(uid)) = (owner, world.get::<Held>(food).map(|h| h.item_uid)) else {
        return;
    };
    // No DoRemoves or ServerUpdate here (unlike ItemCmd): the heartbeat and inventory tick send it.
    crate::item_mod::do_consume(world, owner, uid);
}
