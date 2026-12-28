//! A held entity's owner: its player, the punch RPC, the owner item's condition.

use bevy_ecs::prelude::*;

use super::Held;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::truth::Prefabs;

/// `HeldEntity.handBone` of `e`'s prefab.
pub fn hand_bone(world: &World, e: Entity) -> u32 {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.hand_bone)
        .unwrap_or(0)
}

/// The owning player of a held entity.
pub fn owner_player(world: &World, held: Entity) -> Option<Entity> {
    let owner = world.get::<Held>(held)?.owner?;
    world.resource::<NetIndex>().0.get(&owner).copied()
}

/// port: HeldEntity.SendPunch — ClientRPC `CL_Punch(Vector3 amount, float duration)` to the owner.
#[crate::probe::hit]
pub fn send_punch(world: &mut World, held: Entity, amount: rsf_physics::Vec3, duration: f32) {
    let (Some(id), Some(conn)) = (
        world.get::<Networkable>(held).map(|n| n.id),
        owner_player(world, held)
            .and_then(|p| world.get::<crate::entity::player::Player>(p))
            .and_then(|p| p.owner),
    ) else {
        return;
    };
    let name = world.resource::<crate::truth::StringPool>().get("CL_Punch");
    let mut args = crate::entity::rpc::vector_arg(amount.into());
    args.extend(duration.to_le_bytes());
    crate::entity::rpc::client_rpc(
        &mut world.resource_mut::<crate::net::Outbox>(),
        conn,
        id,
        name,
        args,
    );
}

/// port: Item.TakeOwnershipShare on the owner item of a held entity (`BaseCombatEntity.OnDeployed`'s
/// `fromItem`).
#[crate::probe::hit]
pub fn owner_item_take_ownership(world: &mut World, held: Entity) -> Option<crate::item::Ownership> {
    let (player, uid) = (owner_player(world, held)?, world.get::<Held>(held)?.item_uid);
    let mut inv = world.get_mut::<crate::entity::inventory::PlayerInventory>(player)?;
    let (c, i) = inv.containers.find(uid)?;
    inv.containers.0[c].items[i].take_ownership_share()
}

/// port: BaseCombatEntity.OnDeployed (ItemOwnership) — a share of the planner's item, saved as
/// `ownership` when valid (a reason); the deployer-name fallback has none, so it never saves.
#[crate::probe::hit]
pub fn take_deployed_ownership(world: &mut World, e: Entity, planner: Entity) {
    let combat = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("BaseCombatEntity"));
    if !combat {
        return;
    }
    let Some(s) = owner_item_take_ownership(world, planner).filter(|s| s.reason.as_deref().is_some_and(|r| !r.is_empty())) else { return };
    if let Some(mut r) = world.get_mut::<crate::entity::saved::Restored>(e) {
        let o = rsf_proto::generated::protobuf::ItemOwnershipAmount { username: s.username, reason: s.reason, amount: s.amount };
        r.0.ownership = Some(Box::new(o));
    }
}

/// [`item_lose_condition`] of an AttackEntity's owner item.
pub fn owner_item_lose_condition(world: &mut World, held: Entity, amount: f32) -> bool {
    let (Some(player), Some(uid)) = (
        owner_player(world, held),
        world.get::<Held>(held).map(|h| h.item_uid),
    ) else {
        return true;
    };
    item_lose_condition(world, player, uid, amount)
}

/// port: Item.LoseCondition — of a player's item, `OnBroken` at zero; `true` when it is now
/// unusable (no item, or broken). A changed condition ceiling dirties the container.
#[crate::probe::hit]
pub fn item_lose_condition(world: &mut World, player: Entity, uid: u64, amount: f32) -> bool {
    let amount = crate::plugins::item_hooks::lose_condition(world, player, uid, amount);
    let Some(mut inv) = world.get_mut::<crate::entity::inventory::PlayerInventory>(player) else {
        return true;
    };
    let Some(c) = inv.containers.0.iter_mut().find_map(|c| crate::loot::nested::holder_mut(c, uid)) else {
        return true;
    };
    let Some(i) = c.find(uid) else {
        return true;
    };
    let (dirty, broke) = c.items[i].lose_condition(amount);
    let broken = c.items[i].is_broken();
    if dirty {
        c.dirty = true;
    }
    if broke {
        crate::entity::on_broken::on_broken(world, player, uid);
    }
    broken
}

/// The held entities parented to `player`, in add order (`children::links::sort_in_add_order`).
pub fn children_of(world: &mut World, player: NetId) -> Vec<Entity> {
    let mut v: Vec<_> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &Held), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, _, h)| h.owner == Some(player)).map(|(e, n, _)| (n.id, e)).collect()
    });
    v.sort_by_key(|(id, _)| *id);
    if let Some(p) = world.resource::<NetIndex>().0.get(&player).copied() {
        crate::children::links::sort_in_add_order(world, p, &mut v);
    }
    v.into_iter().map(|(_, e)| e).collect()
}
