//! `KeyLock`: a random key code at deploy, keys crafted from the lock (`RPC_CreateKey` → a
//! `door.key` craft task carrying the code), lock/unlock by the owner or a key holder.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, ItemInstanceData, OwnerInfo};

use super::flags::{self, LOCKED};
use super::lock::{Kind, LockState, fields, user};
use crate::entity::NetworkDirty;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::{Player, life};
use crate::net::ConnId;
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::Blueprints;

pub const RPC_CREATE_KEY: u32 = 4_135_414_453;
pub const RPC_LOCK: u32 = 954_115_386;
pub const RPC_UNLOCK: u32 = 1_663_222_372;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Key {
    pub key_code: i32,
    pub first_key_created: bool,
}

pub fn rpc_name(id: u32) -> Option<&'static str> {
    Some(match id {
        RPC_CREATE_KEY => "RPC_CreateKey",
        RPC_LOCK => "RPC_Lock",
        RPC_UNLOCK => "RPC_Unlock",
        _ => return None,
    })
}

fn key(world: &World, l: Entity) -> Option<Key> {
    match world.get::<LockState>(l)?.kind {
        Kind::Key(k) => Some(k),
        Kind::Code(_) => None,
    }
}

/// port: KeyLock.HasLockPermission — alive, and the owner or holding a key with the code
/// (`FindItemsByItemID` over main, belt and wear; `CanKeyUnlockUs`).
#[crate::probe::hit]
pub fn has_lock_permission(world: &World, l: Entity, player: Entity) -> bool {
    let (Some(s), Some(k)) = (world.get::<LockState>(l), key(world, l)) else {
        return false;
    };
    if world.get::<Player>(player).is_none_or(|p| p.lifestate == life::DEAD) {
        return false;
    }
    if user(world, player) == s.owner {
        return true;
    }
    let Some(key_id) = fields(world, l)
        .and_then(|f| f.key_item_type)
        .and_then(|n| world.resource::<ItemDefinitions>().by_name(&n).map(|d| d.itemid))
    else {
        return false;
    };
    world.get::<PlayerInventory>(player).is_some_and(|inv| {
        inv.containers.0.iter().flat_map(|c| &c.items).any(|i| {
            i.itemid == key_id
                && i.instance_data.as_ref().is_some_and(|d| d.data_int == k.key_code)
        })
    })
}

/// port: KeyLock.OnDeployed — `keyCode = Random.Range(1, 100000)`, then `Lock(deployedBy)`.
#[crate::probe::hit]
pub fn on_deployed(world: &mut World, l: Entity, player: Entity) {
    let code = crate::rand::range_int(world, "KeyLock.OnDeployed", 1, 100_000);
    if let Some(mut s) = world.get_mut::<LockState>(l)
        && let Kind::Key(k) = &mut s.kind
    {
        k.key_code = code;
    }
    lock(world, l, player);
}

/// port: KeyLock.Lock — `CanInteract`, unlocked, permitted: `LockLock` + `SendNetworkUpdate`.
#[crate::probe::hit]
fn lock(world: &mut World, l: Entity, player: Entity) {
    if crate::loot::pickup::can_interact(world, player)
        && !flags::has(world, l, LOCKED)
        && !crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::CanLock, player, l)
        && has_lock_permission(world, l, player)
    {
        flags::set(world, l, LOCKED, true);
    }
}

pub fn on_rpc(world: &mut World, player: Entity, l: Entity, id: u32) {
    match id {
        RPC_LOCK => lock(world, l, player),
        RPC_UNLOCK => {
            if crate::loot::pickup::can_interact(world, player)
                && flags::has(world, l, LOCKED)
                && !crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::CanUnlock, player, l)
                && has_lock_permission(world, l, player)
            {
                flags::set(world, l, LOCKED, false);
            }
        }
        _ => create_key(world, player, l),
    }
}

/// port: KeyLock.RPC_CreateKey — `CanInteract`, unlocked or permitted; the key's blueprint
/// crafted (`CanCraft` → `CraftItem` with `instanceData.dataInt = keyCode`); the first key locks.
#[crate::probe::hit]
fn create_key(world: &mut World, player: Entity, l: Entity) {
    if !crate::loot::pickup::can_interact(world, player)
        || (flags::has(world, l, LOCKED) && !has_lock_permission(world, l, player))
    {
        return;
    }
    let (Some(k), Some(name)) = (key(world, l), fields(world, l).and_then(|f| f.key_item_type))
    else {
        return;
    };
    let Some(bp) = world
        .resource::<ItemDefinitions>()
        .by_name(&name)
        .and_then(|d| world.resource::<Blueprints>().get(d.itemid))
        .cloned()
    else {
        tracing::warn!("RPC_CreateKey: no blueprint for {name} (placebake --extra)");
        return;
    };
    if !crate::craft::crafter::can_craft(world, player, &bp, 1) {
        return;
    }
    let data = ItemInstanceData {
        data_int: k.key_code,
        ..Default::default()
    };
    crate::craft::crafter::craft_item_with(world, player, &bp, 1, 0, 0, Some(Box::new(data)));
    if !k.first_key_created {
        flags::set(world, l, LOCKED, true);
        world.entity_mut(l).insert(NetworkDirty);
        if let Some(mut s) = world.get_mut::<LockState>(l)
            && let Kind::Key(k) = &mut s.kind
        {
            k.first_key_created = true;
        }
    }
}

/// port: BaseEntity.Save's `ownerInfo` (`KeyLock.ShouldNetworkOwnerInfo`): the viewer's own id
/// when it is the owner, else 0.
#[crate::probe::hit]
pub fn save(world: &World, l: Entity, viewer: ConnId, msg: &mut ProtoEntity) {
    let Some(s) = world.get::<LockState>(l).filter(|s| matches!(s.kind, Kind::Key(_))) else {
        return;
    };
    let uid = super::viewer_userid(world, viewer);
    msg.owner_info = Some(Box::new(OwnerInfo {
        steamid: if s.owner == uid { uid } else { 0 },
    }));
}
