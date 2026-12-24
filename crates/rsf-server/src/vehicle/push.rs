//! `BaseVehicle.RPC_WantsPush`: the pusher pays 3 calories; the push itself (`DoPushAction`'s
//! forces) is vanilla's rigidbody, which a replay's pinned poses carry (`super::track`).

use bevy_ecs::prelude::*;

use crate::truth::StringPool;

/// `BaseVehicle.timeSinceLastPush`, sim seconds.
#[derive(Component, Debug, Clone, Copy)]
pub struct LastPush(f32);

/// port: BaseVehicle.get_RecentlyPushed — a push under 1 s ago.
#[crate::probe::hit]
pub fn recently_pushed(world: &World, e: Entity) -> bool {
    world.get::<LastPush>(e).is_some_and(|l| crate::determinism::start::time(world) - l.0 < 1.0)
}

/// `(float)timeSinceLastPush` (never pushed: the TimeSince's 0 stamp).
pub fn since_last_push(world: &World, e: Entity) -> f32 {
    crate::determinism::start::time(world) - world.get::<LastPush>(e).map_or(0.0, |l| l.0)
}

/// port: BaseVehicle.RPC_WantsPush (MaxDistance 5) — not mounted, not pushed within 1 s,
/// `CanPushNow` (`push_rules`), a `rigidBody` (truth; not a sofa, car module or arcade); `false` for another
/// RPC; an owner-locked vehicle by its creator only.
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> bool {
    if name != world.resource::<StringPool>().get("RPC_WantsPush") || world.get::<super::Vehicle>(target).is_none() {
        return false;
    }
    let now = crate::determinism::start::time(world);
    if tracing::enabled!(target: "rsf_server::vehicle::push", tracing::Level::DEBUG) {
        let class = super::prefab(world, target).map(|p| p.type_name.clone()).unwrap_or_default();
        let can = super::push_rules::can_push_now(world, player, target);
        tracing::debug!(target: "rsf_server::vehicle::push", "{class}: CanPushNow {can}, stationary {}", crate::base::flags::has(world, target, crate::base::flags::RESERVED7));
    }
    if !crate::rpc_surface::guards::test(world, player, target, name, crate::rpc_surface::Guard::distance(5.0))
        || world.get::<super::Mounted>(player).is_some()
        || world.get::<LastPush>(target).is_some_and(|l| now - l.0 < 1.0)
        || (super::base_vehicle::only_owner_accessible(world, target) && super::base_vehicle::owner::creator(world, target) != Some(player))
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
    // `if (rigidBody.IsSleeping()) rigidBody.WakeUp()`, then PlayerHelicopter.DoPushAction's
    // `AddForce(up × 3)`, never zero
    if let Some(mut en) = world.get_mut::<super::engine::Engine>(target).filter(|en| en.0.kind == rsf_vehicle::Kind::Heli) {
        en.0.heli.body.add_force();
    } else {
        super::engine::pinned_wake::pushed(world, target);
    }
    motor_rowboat_effect(world, target);
    true
}

/// `MotorRowboat.DoPushAction`'s effect: `pushWaterEffect` while Flag_Submerged, else `pushLandEffect`.
fn motor_rowboat_effect(world: &mut World, boat: Entity) {
    // TODO(exact): Kayak.DoPushAction picks by `buoyancy.timeOutOfWater < 0.1`, which kayaks don't simulate
    let submerged = crate::base::flags::has(world, boat, crate::base::flags::RESERVED9);
    let field = if submerged { "pushWaterEffect" } else { "pushLandEffect" };
    let path = super::prefab(world, boat)
        .filter(|p| p.is("MotorRowboat"))
        .and_then(|p| p.fields.vehicle.as_ref()?.effect(field).map(str::to_owned));
    if let Some(path) = path {
        crate::combat::effects::run_on(world, &path, boat, 0, rsf_physics::Vec3::ZERO, rsf_physics::Vec3::ZERO, 0, 0);
    }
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
