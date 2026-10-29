//! Held entities: the world entity of a belt item (`ItemModEntity` → `HeldEntity`), parented to
//! its owner's hand and networked to the owner only until held.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::{ItemId, NetworkableId};
use rsf_proto::generated::protobuf::{
    BaseMelee, Entity as ProtoEntity, HeldEntity as ProtoHeld, ParentInfo,
};

pub use super::holster::Vis;
use super::groups::{Groups, SubscriberIndex, destroy_on, queue_for, switch_group};
use super::network::send_network_group_change;
use super::save::should_network_to;
use super::saved::LimitNetworking;
use super::visibility::LIMBO_GROUP;
use super::{NetId, NetIds, NetIndex, NetworkDirty, Networkable, Transform};
use crate::sim::SimTime;
use crate::truth::Prefabs;

/// `BaseEntity.Flags`.
pub mod entity_flags {
    pub const ON: i32 = 0x2;
    pub const ON_FIRE: i32 = 0x4;
    pub const DISABLED: i32 = 0x40;
    /// `Reserved4`: HeldEntity's "deployed".
    pub const HELD: i32 = 0x400;
}

#[derive(Component, Debug, Clone)]
pub struct Held {
    /// `ownerItemUID`.
    pub item_uid: u64,
    /// The parent player (`SetOwnerPlayer`), and the bone.
    pub owner: Option<NetId>,
    pub bone: u32,
    /// `BaseEntity.flags`.
    pub flags: i32,
    /// `BaseMelee.canThrowAsProjectile` / `onlyThrowAsProjectile`, for melee prefabs.
    pub melee: Option<(bool, bool)>,
    /// `currentVisState`.
    pub vis: Vis,
    /// `holsterVisible`.
    pub holster_visible: bool,
}

/// port: ItemModEntity.OnItemCreated → CreateEntity + Spawn — `limitNetworking` from the start,
/// so it spawns into Limbo; `SetupHeldEntity` without a parent: `SetHeld(false)`.
pub fn spawn(world: &mut World, prefab: u32, item_uid: u64) -> NetId {
    let id = world.resource_mut::<NetIds>().take();
    let info = world
        .resource::<Prefabs>()
        .get(prefab)
        .cloned()
        .unwrap_or_default();
    let held = Held {
        item_uid,
        owner: None,
        bone: info.hand_bone.unwrap_or(0),
        flags: entity_flags::DISABLED,
        melee: info
            .is("BaseMelee")
            .then_some((info.can_throw_as_projectile, info.only_throw_as_projectile)),
        vis: Vis::Invis,
        holster_visible: false,
    };
    let net = Networkable {
        id,
        prefab_id: prefab,
        group: None,
        creation_frame: world.resource::<SimTime>().frame,
    };
    let e = world
        .spawn((net, Transform::default(), held, LimitNetworking))
        .id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    switch_group(world, e, LIMBO_GROUP);
    crate::guns::magazine::server_init(world, e);
    id
}

/// `ourEntity as HeldEntity` — an item entity that is no HeldEntity (a weapon mod) never parents
/// to a player (`ItemModEntity.ParentToPlayer` fails): it stays limited and Disabled in Limbo.
/// A prefab without a class chain (test fixtures) counts as one.
pub fn is_held_entity(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_none_or(|p| p.chain.is_empty() || p.is("HeldEntity"))
}

/// port: HeldEntity.SetOwnerPlayer — parent to the player's hand bone (the child inherits the
/// parent's group: `UpdateNetworkGroup` + GroupChange), then `SetHeld(false)`.
pub fn set_owner_player(world: &mut World, held: NetId, player: Entity) {
    let Some(&e) = world.resource::<NetIndex>().0.get(&held) else {
        return;
    };
    if !is_held_entity(world, e) {
        return;
    }
    let Some(owner) = world.get::<Networkable>(player).map(|n| (n.id, n.group)) else {
        return;
    };
    let hand = hand_bone(world, e);
    if let Some(mut h) = world.get_mut::<Held>(e) {
        h.owner = Some(owner.0);
        h.bone = hand;
    }
    if let Some(g) = owner.1
        && switch_group(world, e, g)
    {
        send_network_group_change(world, e);
    }
    set_held(world, e, false);
}

/// port: HeldEntity.ClearOwnerPlayer — `SetHeld(false)`, then `SetParent(null)` (`unparent`).
pub fn clear_owner_player(world: &mut World, held: NetId) {
    let Some(&e) = world.resource::<NetIndex>().0.get(&held) else {
        return;
    };
    set_held(world, e, false);
    unparent(world, e);
}

/// port: BaseEntity.SetParent(null) for a held entity — a limited one is destroyed on its old
/// owner's client (`DestroyOnClient`), and limitNetworking moves it to Limbo
/// (BaseEntity.UpdateNetworkGroup), destroying it on the old group's subscribers.
pub fn unparent(world: &mut World, e: Entity) {
    let held = world.get::<Networkable>(e).map_or(NetId(0), |n| n.id);
    let old = world.get_mut::<Held>(e).and_then(|mut h| h.owner.take());
    let owner_conn = old
        .and_then(|o| world.resource::<NetIndex>().0.get(&o).copied())
        .and_then(|p| world.get::<super::player::Player>(p))
        .and_then(|p| p.owner);
    if let Some(conn) = owner_conn
        && world.get::<LimitNetworking>(e).is_some()
    {
        destroy_on(world, &[conn], held);
    }
    if switch_group(world, e, LIMBO_GROUP) {
        send_network_group_change(world, e);
    }
}

/// port: HeldEntity.SetHeld — Reserved4 = held; not held is invisible (`UpdateVisiblity_Invis`:
/// back to the hand bone, limitNetworking, Disabled); `SendNetworkUpdate`. Holding keeps the
/// current bone: `UpdatedVisibleHolsteredItems` moves it to the hand.
pub fn set_held(world: &mut World, e: Entity, held: bool) {
    if !held {
        super::holster::update_visibility_invis(world, e);
    }
    let Some(mut h) = world.get_mut::<Held>(e) else {
        return;
    };
    h.flags = if held {
        (h.flags | entity_flags::HELD) & !entity_flags::DISABLED
    } else {
        (h.flags & !entity_flags::HELD) | entity_flags::DISABLED
    };
    set_limit_networking(world, e, !held);
    world.entity_mut(e).insert(NetworkDirty);
    let owner = world
        .get::<Held>(e)
        .and_then(|h| h.owner)
        .and_then(|o| world.resource::<NetIndex>().0.get(&o).copied());
    if super::torch::is_toggleable(world, e) {
        super::torch::on_held_changed(world, e);
    } else {
        super::attack::on_held_changed(world, e, owner);
    }
    crate::guns::reload::on_held_changed(world, e);
    crate::liquid::on_held_changed(world, e);
}

/// port: BaseNetworkable.limitNetworking (setter) — OnNetworkLimitStart destroys it on the
/// subscribers that may no longer see it; OnNetworkLimitEnd queues it for all of them.
pub(super) fn set_limit_networking(world: &mut World, e: Entity, on: bool) {
    if world.get::<LimitNetworking>(e).is_some() == on {
        return;
    }
    let Some(net) = world.get::<Networkable>(e).cloned() else {
        return;
    };
    let subs = net
        .group
        .map(|g| world.resource::<Groups>().subscribers(g).to_vec())
        .unwrap_or_default();
    if on {
        world.entity_mut(e).insert(LimitNetworking);
        let index = world.resource::<SubscriberIndex>().0.clone();
        let gone: Vec<_> = subs
            .into_iter()
            .filter(|c| {
                index
                    .get(c)
                    .is_some_and(|&v| !should_network_to(world, e, v))
            })
            .collect();
        if !gone.is_empty() {
            destroy_on(world, &gone, net.id);
        }
    } else {
        world.entity_mut(e).remove::<LimitNetworking>();
        for c in subs {
            queue_for(world, c, net.id);
        }
    }
}

/// port: HeldEntity.Save + BaseEntity.Save's flags/parent + BaseMelee.Save (network branch).
pub fn save_held(h: &Held, msg: &mut ProtoEntity) {
    if let Some(b) = msg.base_entity.as_mut() {
        b.flags = h.flags;
    }
    msg.parent = h.owner.map(|o| {
        Box::new(ParentInfo {
            uid: NetworkableId(o.0),
            bone: h.bone,
        })
    });
    msg.held_entity = Some(Box::new(ProtoHeld {
        item_uid: ItemId(h.item_uid),
    }));
    msg.base_melee = h.melee.map(|(can, only)| {
        Box::new(BaseMelee {
            can_throw_as_projectile: can,
            only_throw_as_projectile: only,
        })
    });
}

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
pub fn send_punch(world: &mut World, held: Entity, amount: rsf_physics::Vec3, duration: f32) {
    let (Some(id), Some(conn)) = (
        world.get::<Networkable>(held).map(|n| n.id),
        owner_player(world, held)
            .and_then(|p| world.get::<super::player::Player>(p))
            .and_then(|p| p.owner),
    ) else {
        return;
    };
    let name = world.resource::<crate::truth::StringPool>().get("CL_Punch");
    let mut args = super::rpc::vector_arg(amount.into());
    args.extend(duration.to_le_bytes());
    super::rpc::client_rpc(
        &mut world.resource_mut::<crate::net::Outbox>(),
        conn,
        id,
        name,
        args,
    );
}

/// port: AttackEntity.LoseCondition → Item.LoseCondition on the owner item; `true` when the
/// weapon is now unusable (no item, or broken). A changed condition ceiling dirties the container.
pub fn owner_item_lose_condition(world: &mut World, held: Entity, amount: f32) -> bool {
    let (Some(player), Some(uid)) = (
        owner_player(world, held),
        world.get::<Held>(held).map(|h| h.item_uid),
    ) else {
        return true;
    };
    let Some(mut inv) = world.get_mut::<super::inventory::PlayerInventory>(player) else {
        return true;
    };
    let Some((c, i)) = inv.containers.find(uid) else {
        return true;
    };
    let (dirty, _) = inv.containers.0[c].items[i].lose_condition(amount);
    let broken = inv.containers.0[c].items[i].is_broken();
    if dirty {
        inv.containers.0[c].dirty = true;
    }
    broken
}

/// The held entities parented to `player`, by id.
pub fn children_of(world: &mut World, player: NetId) -> Vec<Entity> {
    let mut v: Vec<_> = world
        .query::<(Entity, &Networkable, &Held)>()
        .iter(world)
        .filter(|(_, _, h)| h.owner == Some(player))
        .map(|(e, n, _)| (n.id, e))
        .collect();
    v.sort_by_key(|(id, _)| *id);
    v.into_iter().map(|(_, e)| e).collect()
}
