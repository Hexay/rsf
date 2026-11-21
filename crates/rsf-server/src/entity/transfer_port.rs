//! `BaseEntity` Nexus transfer protection (BaseEntity.cs:2261-2286). Breadth pass: unwired.

use bevy_ecs::prelude::*;

use super::flags_port::{FlagsUpdateMode, is_transfer_protected, start_set_flags};
use super::groups::Groups;
use super::hierarchy_port::get_parent_entity;
use super::Networkable;
use crate::base::flags::PROTECTED;
use crate::net::ConnId;

/// `BaseEntity._transferProtectionRemaining`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct TransferProtection(pub f32);

/// port: BaseNetworkable.GetSubscribers — the group's subscribers; none outside a group.
#[crate::probe::hit]
pub fn get_subscribers(world: &World, e: Entity) -> Option<Vec<ConnId>> {
    let g = world.get::<Networkable>(e)?.group?;
    Some(world.resource::<Groups>().subscribers(g).to_vec())
}

/// port: BaseEntity.DisableTransferProtection — up through protected parents, the flag off
/// (SendNetworkUpdate), every subscriber re-queued, then each child.
/// TODO(exact): `CancelInvoke(DisableTransferProtectionAction)` (ours never schedules it).
#[crate::probe::hit]
pub fn disable_transfer_protection(world: &mut World, e: Entity) {
    if let Some(p) = get_parent_entity(world, e)
        && is_transfer_protected(world, p)
    {
        disable_transfer_protection(world, p);
    }
    if is_transfer_protected(world, e) {
        let scope = start_set_flags(world, e, FlagsUpdateMode::SendNetworkUpdate);
        scope.set(world, PROTECTED, false, false);
        scope.dispose(world);
        if let (Some(subs), Some(id)) = (get_subscribers(world, e), world.get::<Networkable>(e).map(|n| n.id)) {
            for c in subs {
                super::groups::queue_for(world, c, id);
            }
        }
        if let Some(mut t) = world.get_mut::<TransferProtection>(e) {
            t.0 = 0.0;
        }
    }
    for c in crate::children::children_of(world, e) {
        disable_transfer_protection(world, c);
    }
}
