//! What a held entity passes on to its own children (a gun's `ProjectileWeaponMod`s): its network
//! group, its new parent, and its `limitNetworking` starting or ending.

use bevy_ecs::prelude::*;

use super::{NetIndex, NetworkDirty};
use super::groups::{SubscriberIndex, on_network_subscribers_enter, on_network_subscribers_leave, switch_group_then};
use super::held::Held;
use super::networkable_port::NetChildren;
use super::player::Player;
use super::save::should_network_to;
use super::transfer_port::get_subscribers;
use crate::base::slots::Child;

/// `children` of `e` that are item entities, in add order: gun mods, and the cassette in a recorder.
pub fn of(world: &World, e: Entity) -> Vec<Entity> {
    let kids = world.get::<NetChildren>(e).map_or(&[][..], |c| &c.0[..]);
    let follows = |&c: &Entity| world.get::<Held>(c).is_some() || crate::deployable::media::cassette::is_cassette(world, c);
    kids.iter().copied().filter(follows).collect()
}

/// `GetParentEntity` of an item entity on anything but a player: the gun a mod is on, the recorder a cassette is in.
pub fn holder(world: &World, e: Entity) -> Option<Entity> {
    let owner = match world.get::<Held>(e) {
        Some(h) => h.owner?,
        None => world.get::<Child>(e).filter(|_| crate::deployable::media::cassette::is_cassette(world, e))?.parent,
    };
    let p = world.resource::<NetIndex>().0.get(&owner).copied()?;
    (p != e && world.get::<Player>(p).is_none()).then_some(p)
}

/// `net.SwitchGroup` with `OnNetworkGroupChange`'s children: they inherit the group, no `GroupChange`.
pub fn switch_group(world: &mut World, e: Entity, group: u32) -> bool {
    switch_group_then(world, e, group, |world| {
        for c in of(world, e) {
            switch_group(world, c, group);
        }
    })
}

/// `BaseEntity.SendChildrenNetworkUpdate`: their group already followed (`switch_group`).
pub(super) fn send_children_network_update(world: &mut World, e: Entity) {
    for c in all(world, e) {
        world.entity_mut(c).insert(NetworkDirty);
    }
}

/// `BaseEntity.SendChildrenNetworkUpdateImmediate` of a player: as [`send_children_network_update`], sent now.
pub(crate) fn send_children_network_update_immediate(world: &mut World, e: Entity) {
    for c in all(world, e) {
        super::network::send_network_update_immediate(world, c);
    }
}

/// port: BaseNetworkable.OnNetworkLimitStart — destroyed on the subscribers that may no longer see
/// it, then the same for each child.
#[crate::probe::hit]
pub(super) fn on_network_limit_start(world: &mut World, e: Entity) {
    let Some(subs) = get_subscribers(world, e).filter(|s| !s.is_empty()) else { return };
    let index = world.resource::<SubscriberIndex>().0.clone();
    let gone: Vec<_> = subs.into_iter().filter(|c| index.get(c).is_some_and(|&v| !should_network_to(world, e, v))).collect();
    on_network_subscribers_leave(world, e, &gone);
    for c in all(world, e) {
        on_network_limit_start(world, c);
    }
}

/// port: BaseNetworkable.OnNetworkLimitEnd — queued for all its subscribers, then each child.
#[crate::probe::hit]
pub(super) fn on_network_limit_end(world: &mut World, e: Entity) {
    let Some(subs) = get_subscribers(world, e) else { return };
    on_network_subscribers_enter(world, e, &subs);
    for c in all(world, e) {
        on_network_limit_end(world, c);
    }
}

/// `children` of `e`, in add order.
pub(crate) fn all(world: &World, e: Entity) -> Vec<Entity> {
    world.get::<NetChildren>(e).map_or_else(Vec::new, |c| c.0.clone())
}
