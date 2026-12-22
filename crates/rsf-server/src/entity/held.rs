//! Held entities: the world entity of a belt item (`ItemModEntity` → `HeldEntity`), parented to
//! its owner's hand and networked to the owner only until held.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::{ItemId, NetworkableId};
use rsf_proto::generated::protobuf::{
    BaseMelee, Entity as ProtoEntity, HeldEntity as ProtoHeld, MapEntity as ProtoMapEntity,
    ParentInfo,
};

pub use super::holster::Vis;
use super::groups::{Groups, SubscriberIndex, destroy_on, queue_for, switch_group};
use super::network::send_network_group_change;
use super::save::{SaveInfo, should_network_to};
use super::saved::LimitNetworking;
use super::visibility::LIMBO_GROUP;
use super::{NetId, NetIds, NetIndex, NetworkDirty, Networkable, Transform};
use crate::sim::SimTime;
use crate::truth::Prefabs;

#[path = "held_owner.rs"]
mod owner;
pub use owner::{
    children_of, hand_bone, owner_item_lose_condition, owner_item_take_ownership, owner_player, send_punch,
    take_deployed_ownership,
};

/// `BaseEntity.Flags`.
pub mod entity_flags {
    pub const ON: i32 = 0x2;
    pub const ON_FIRE: i32 = 0x4;
    pub const DISABLED: i32 = 0x40;
    /// `Reserved4`: HeldEntity's "deployed".
    pub const HELD: i32 = 0x400;
}

#[derive(Component, Debug, Clone)]
#[component(on_insert = crate::children::links::on_link::<Held>, on_remove = crate::children::links::on_unlink::<Held>)]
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
#[crate::probe::hit]
pub fn spawn(world: &mut World, prefab: u32, item_uid: u64) -> NetId {
    let id = world.resource_mut::<NetIds>().take();
    spawn_as(world, prefab, item_uid, id);
    id
}

/// [`spawn`] under a known uid (a pinned NPC's item that vanilla never networked).
pub fn spawn_as(world: &mut World, prefab: u32, item_uid: u64, id: NetId) {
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
    crate::guns::magazine::invoke_delayed_mod_setup(world, e);
    crate::weapons::flamethrower::server_init(world, e, None);
    crate::weapons::chainsaw::server_init(world, e, None);
    super::network::send_network_update_immediate(world, e);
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
#[crate::probe::hit]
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
    let mut was = None;
    if let Some(mut h) = world.get_mut::<Held>(e) {
        was = h.owner.replace(owner.0);
        h.bone = hand;
    }
    crate::children::links::relink_ids(world, e, was, Some(owner.0));
    if let Some(g) = owner.1
        && switch_group(world, e, g)
    {
        send_network_group_change(world, e);
    }
    log_parent(world, e);
    set_held(world, e, false);
}

/// A held entity's `SetParent` in the det spawn log: ours' parent link is `Held.owner`.
pub(crate) fn log_parent(world: &World, e: Entity) {
    let owner = world.get::<Held>(e).and_then(|h| h.owner).and_then(|o| world.resource::<NetIndex>().0.get(&o).copied());
    crate::determinism::spawnlog::parented(world, e, owner);
}

/// port: BaseEntity.SetParent(BaseEntity,UInt32,Boolean,Boolean) of a turret's gun (`TryAddWeaponToTurret`) — onto
/// `parent`'s `bone` (its group), networked and not Disabled. The pose and flags: `autoturret::attach`.
#[crate::probe::hit]
pub fn attach_to_entity(world: &mut World, e: Entity, parent: Entity, bone: u32) {
    let Some((pid, group)) = world.get::<Networkable>(parent).map(|n| (n.id, n.group)) else {
        return;
    };
    let mut was = None;
    if let Some(mut h) = world.get_mut::<Held>(e) {
        was = h.owner.replace(pid);
        h.bone = bone;
        h.flags &= !entity_flags::DISABLED;
    }
    crate::children::links::relink_ids(world, e, was, Some(pid));
    if let Some(g) = group
        && switch_group(world, e, g)
    {
        send_network_group_change(world, e);
    }
    log_parent(world, e);
    set_limit_networking(world, e, false);
    world.entity_mut(e).insert(NetworkDirty);
}

/// port: HeldEntity.ClearOwnerPlayer — `SetHeld(false)`, then `SetParent(null)` (`unparent`).
#[crate::probe::hit]
pub fn clear_owner_player(world: &mut World, held: NetId) {
    let Some(&e) = world.resource::<NetIndex>().0.get(&held) else {
        return;
    };
    set_held(world, e, false);
    unparent(world, e);
}

/// port: BaseEntity.SetParent(BaseEntity,bool,bool) (null) for a held entity — a limited one is destroyed on its old
/// owner's client (`DestroyOnClient`), and limitNetworking moves it to Limbo
/// (BaseEntity.UpdateNetworkGroup), destroying it on the old group's subscribers.
#[crate::probe::hit]
pub fn unparent(world: &mut World, e: Entity) {
    let held = world.get::<Networkable>(e).map_or(NetId(0), |n| n.id);
    let old = world.get_mut::<Held>(e).and_then(|mut h| h.owner.take());
    crate::children::links::relink_ids(world, e, old, None);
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
    log_parent(world, e);
}

/// port: HeldEntity.SetHeld — Reserved4 = held; not held is invisible (`UpdateVisiblity_Invis`:
/// back to the hand bone, limitNetworking, Disabled); `SendNetworkUpdate`. Holding keeps the
/// current bone: `UpdatedVisibleHolsteredItems` moves it to the hand.
#[crate::probe::hit]
pub fn set_held(world: &mut World, e: Entity, held: bool) {
    crate::weapons::chainsaw::set_held(world, e, held);
    crate::weapons::jackhammer::set_held(world, e, held);
    crate::deployable::electric::detonator_set_held(world, e, held);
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
        crate::weapons::flamethrower::on_held_changed(world, e);
        super::attack::on_held_changed(world, e, owner);
    }
    crate::guns::reload::on_held_changed(world, e);
    crate::guns::paintball::on_held_changed(world, e);
    crate::liquid::on_held_changed(world, e);
}

/// port: BaseNetworkable.limitNetworking (setter) — OnNetworkLimitStart destroys it on the
/// subscribers that may no longer see it; OnNetworkLimitEnd queues it for all of them.
#[crate::probe::hit]
pub(crate) fn set_limit_networking(world: &mut World, e: Entity, on: bool) {
    if on {
        // holstered while its NPC hid: limited on its own now, so it stays so when the NPC shows
        world.entity_mut(e).remove::<crate::npc::HiddenWithParent>();
    }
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

/// port: HeldEntity.Save + BaseEntity.Save's flags/parent.
/// port: MapEntity.Save — no `ImageUpdate` yet, so a new map's images stay 0; a loaded one keeps
/// its record's (`Restored`).
#[crate::probe::hit]
pub fn save_map(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let is_map = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("MapEntity"));
    if is_map && msg.map_entity.is_none() {
        msg.map_entity = Some(Box::new(ProtoMapEntity {
            fog_images: vec![0; 1],
            paint_images: vec![0; 144],
        }));
    }
}

/// port: ProjectileWeaponMod.Save — a weapon mod's item entity is no HeldEntity: no
/// `heldEntity`, and `serverZoomLevel` stays 0 (`SetZoomLevel` is not ported).
#[crate::probe::hit]
pub fn save_held(world: &World, e: Entity, h: &Held, info: SaveInfo, msg: &mut ProtoEntity) {
    if let Some(b) = msg.base_entity.as_mut() {
        b.flags = h.flags;
    }
    if !is_held_entity(world, e) {
        let weapon_mod = world
            .get::<Networkable>(e)
            .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
            .is_some_and(|p| p.is("ProjectileWeaponMod"));
        if weapon_mod {
            msg.projectile_weapon_mod = Some(Box::default());
        }
        return;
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
    if h.melee.is_some() {
        save_melee(world, e, info, msg);
    }
}

/// port: BaseMelee.Save — network only.
#[crate::probe::hit]
fn save_melee(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let melee = world.get::<Held>(e).and_then(|h| h.melee);
    msg.base_melee = melee.filter(|_| !info.for_disk).map(|(can, only)| {
        Box::new(BaseMelee {
            can_throw_as_projectile: can,
            only_throw_as_projectile: only,
        })
    });
}
