//! `BaseVehicle.RPC_WantsPush`: the pusher pays 3 calories; the push itself (`DoPushAction`'s
//! forces) is vanilla's rigidbody, which a replay's pinned poses carry (`super::track`).

use bevy_ecs::prelude::*;

use crate::sim::SimTime;
use crate::truth::StringPool;

/// `BaseVehicle.timeSinceLastPush`, sim seconds.
#[derive(Component, Debug, Clone, Copy)]
pub struct LastPush(f32);

/// port: BaseVehicle.get_RecentlyPushed — a push under 1 s ago.
#[crate::probe::hit]
pub fn recently_pushed(world: &World, e: Entity) -> bool {
    world.get::<LastPush>(e).is_some_and(|l| world.resource::<SimTime>().seconds() - l.0 < 1.0)
}

/// port: BaseVehicle.RPC_WantsPush (MaxDistance 5) — not mounted, not pushed within 1 s,
/// `CanPushNow` (`push_rules`), a `rigidBody` (truth; not a sofa, car module or arcade); `false` for another
/// RPC. TODO `OnlyOwnerAccessible` (`Locked` and not the creator): creators are not tracked.
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> bool {
    if name != world.resource::<StringPool>().get("RPC_WantsPush") || world.get::<super::Vehicle>(target).is_none() {
        return false;
    }
    let now = world.resource::<SimTime>().seconds();
    if tracing::enabled!(target: "rsf_server::vehicle::push", tracing::Level::DEBUG) {
        let class = super::prefab(world, target).map(|p| p.type_name.clone()).unwrap_or_default();
        let can = super::push_rules::can_push_now(world, player, target);
        tracing::debug!(target: "rsf_server::vehicle::push", "{class}: CanPushNow {can}, stationary {}", crate::base::flags::has(world, target, crate::base::flags::RESERVED7));
    }
    if !crate::rpc_surface::guards::test(world, player, target, name, crate::rpc_surface::Guard::distance(5.0))
        || world.get::<super::Mounted>(player).is_some()
        || world.get::<LastPush>(target).is_some_and(|l| now - l.0 < 1.0)
        || !super::push_rules::can_push_now(world, player, target)
        || !super::prefab(world, target).is_some_and(|p| p.fields.vehicle.as_ref().is_some_and(|v| v.has_rigid_body))
    {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsPush: refused");
        return true;
    }
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnVehiclePush, target, player) {
        return true;
    }
    if let Some(mut m) = world.get_mut::<crate::metabolism::Metabolism>(player) {
        m.calories.subtract(3.0);
    }
    crate::metabolism::send::send_changes(world, player);
    world.entity_mut(target).insert(LastPush(now));
    true
}
