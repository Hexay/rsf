//! `BaseVehicle.RPC_WantsPush`: the pusher pays 3 calories; the push itself is `push_action`.

use bevy_ecs::prelude::*;

use crate::truth::StringPool;

/// `BoatBuildingBlock.RPC_WantsPushParentBoat`
const PUSH_PARENT_BOAT: u32 = 2_419_844_654;

/// `BaseVehicle.timeSinceLastPush`, sim seconds.
#[derive(Component, Debug, Clone, Copy)]
pub struct LastPush(f32);

/// port: BaseVehicle.get_RecentlyPushed — a push under 1 s ago.
#[crate::probe::hit]
pub fn recently_pushed(world: &World, e: Entity) -> bool {
    world.get::<LastPush>(e).is_some_and(|l| crate::determinism::start::time(world) - l.0 < 1.0)
}

/// `(float)timeSinceLastPush` (never pushed: the TimeSince's 0 stamp, on vanilla's clock).
pub fn since_last_push(world: &World, e: Entity) -> f32 {
    crate::determinism::start::time(world) - world.get::<LastPush>(e).map_or_else(|| super::engine::vanilla_time_zero(world), |l| l.0)
}

/// `RPC_WantsPush` and a boat block's `RPC_WantsPushParentBoat` (both `MaxDistance(5)`, each on its own target);
/// `false` for another RPC.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> bool {
    let pool = world.resource::<StringPool>();
    let vehicle = if name == pool.get("RPC_WantsPush") && world.get::<super::Vehicle>(target).is_some() {
        Some(target)
    } else if name == PUSH_PARENT_BOAT && super::prefab(world, target).is_some_and(|p| p.is("BoatBuildingBlock")) {
        crate::events::cargo::sub_entities_port::get_parent_player_boat(world, Some(target), false)
    } else {
        return false;
    };
    if !crate::rpc_surface::guards::test(world, player, target, name, crate::rpc_surface::Guard::distance(5.0)) {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsPush: MaxDistance(5)");
    } else if let Some(v) = vehicle {
        wants_push(world, player, v);
    }
    true
}

/// port: BaseVehicle.RPC_WantsPush — not mounted, not pushed within 1 s, `CanPushNow` (`push_rules`), a `rigidBody`
/// (truth; not a sofa, car module or arcade); an owner-locked vehicle by its creator only.
#[crate::probe::hit]
fn wants_push(world: &mut World, player: Entity, target: Entity) {
    let now = crate::determinism::start::time(world);
    if tracing::enabled!(target: "rsf_server::vehicle::push", tracing::Level::DEBUG) {
        let class = super::prefab(world, target).map(|p| p.type_name.clone()).unwrap_or_default();
        let can = super::push_rules::can_push_now(world, player, target);
        tracing::debug!(target: "rsf_server::vehicle::push", "{class}: CanPushNow {can}, stationary {}", crate::base::flags::has(world, target, crate::base::flags::RESERVED7));
    }
    if world.get::<super::Mounted>(player).is_some()
        || world.get::<LastPush>(target).is_some_and(|l| now - l.0 < 1.0)
        || (super::base_vehicle::only_owner_accessible(world, target) && super::base_vehicle::owner::creator(world, target) != Some(player))
        || !super::push_rules::can_push_now(world, player, target)
        || !super::prefab(world, target).is_some_and(|p| p.fields.vehicle.as_ref().is_some_and(|v| v.has_rigid_body))
    {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsPush: refused");
        return;
    }
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnVehiclePush, target, player) {
        return;
    }
    if let Some(mut m) = world.get_mut::<crate::metabolism::Metabolism>(player) {
        m.calories.subtract(3.0);
    }
    crate::metabolism::send::send_changes(world, player);
    world.entity_mut(target).insert(LastPush(now));
    // the sleep model of a heli without a simulated body: WakeUp, then DoPushAction's AddForces, never zero
    if let Some(mut en) = world.get_mut::<super::engine::Engine>(target).filter(|en| en.0.kind == rsf_vehicle::Kind::Heli) {
        en.0.heli.last_push = now;
        en.0.heli.body.add_force();
    } else {
        super::engine::pinned_wake::pushed(world, target);
    }
    super::push_action::push(world, player, target);
    super::push_action::boat_effect(world, target);
}

crate::probe::inventory::submit! {
    // no push yet: vanilla's TimeSince holds 0 (a replay's sim clock may start under 1 s, so absent
    // stays "never pushed" in play)
    crate::watch::Field {
        path: "timeSinceLastPush",
        read: |w, e| w.get::<super::Vehicle>(e).map(|_| crate::probe::V::F32(w.get::<LastPush>(e).map_or(0.0, |l| l.0))),
        set: Some(|w, e, v| {
            let t = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            w.entity_mut(e).insert(LastPush(t));
            Ok(())
        }),
    }
}
