//! What a held entity passes on to its own children (a gun's `ProjectileWeaponMod`s): its network
//! group, and its `limitNetworking` starting or ending.

use bevy_ecs::prelude::*;

use super::groups::{Groups, SubscriberIndex, destroy_on, queue_for, switch_group_then};
use super::held::Held;
use super::networkable_port::NetChildren;
use super::player::Player;
use super::save::should_network_to;
use super::{NetIndex, Networkable};

/// `children` of `e` that are item entities, in add order.
pub fn of(world: &World, e: Entity) -> Vec<Entity> {
    let kids = world.get::<NetChildren>(e).map_or(&[][..], |c| &c.0[..]);
    kids.iter().copied().filter(|&c| world.get::<Held>(c).is_some()).collect()
}

/// `GetParentEntity` of an item entity on anything but a player: the gun a mod is on.
pub fn holder(world: &World, e: Entity) -> Option<Entity> {
    let owner = world.get::<Held>(e)?.owner?;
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

/// port: BaseNetworkable.OnNetworkLimitStart — destroyed on the subscribers that may no longer see
/// it, then the same for each child.
#[crate::probe::hit]
pub(super) fn on_network_limit_start(world: &mut World, e: Entity) {
    let Some((id, subs)) = subscribers(world, e) else { return };
    if subs.is_empty() {
        return;
    }
    let index = world.resource::<SubscriberIndex>().0.clone();
    let gone: Vec<_> = subs.into_iter().filter(|c| index.get(c).is_some_and(|&v| !should_network_to(world, e, v))).collect();
    if !gone.is_empty() {
        destroy_on(world, &gone, id);
    }
    for c in all(world, e) {
        on_network_limit_start(world, c);
    }
}

/// port: BaseNetworkable.OnNetworkLimitEnd — queued for all its subscribers, then each child.
#[crate::probe::hit]
pub(super) fn on_network_limit_end(world: &mut World, e: Entity) {
    let Some((id, subs)) = subscribers(world, e) else { return };
    for c in subs {
        queue_for(world, c, id);
    }
    for c in all(world, e) {
        on_network_limit_end(world, c);
    }
}

fn all(world: &World, e: Entity) -> Vec<Entity> {
    world.get::<NetChildren>(e).map_or_else(Vec::new, |c| c.0.clone())
}

fn subscribers(world: &World, e: Entity) -> Option<(super::NetId, Vec<crate::net::ConnId>)> {
    let net = world.get::<Networkable>(e)?;
    let subs = net.group.map(|g| world.resource::<Groups>().subscribers(g).to_vec()).unwrap_or_default();
    Some((net.id, subs))
}
