//! A static SAM (`staticRespawn`, monument SAMs) never dies: Die leaves it Dead with Reserved1 and
//! SelfHeal revives it `samsite.staticrepairseconds` later (also after a load that saved it broken).

use bevy_ecs::prelude::*;
use rsf_physics::v3;

use super::{Sam, scan, schedule};
use crate::base::flags::RESERVED1;
use crate::combat::hurt::{set_dead, set_health};
use crate::deployable::ctx;
use crate::math::unity as u;

/// `SamSite.staticrepairseconds`.
fn repair_seconds(world: &World) -> f32 {
    super::convar(world, "samsite.staticrepairseconds", 1200.0)
}

fn is_static(world: &World, e: Entity) -> bool {
    world.get::<Sam>(e).is_some_and(|s| s.static_respawn)
}

/// `using StartSetFlags(SendNetworkUpdate)` with one flag.
fn set_broken(world: &mut World, e: Entity, on: bool) {
    if ctx::set_local(world, e, RESERVED1, on) {
        ctx::update(world, e);
    }
}

/// `Die()` on a static SAM ([`static_die`], `true`); `false` for any other entity (base Die).
pub fn die(world: &mut World, e: Entity) -> bool {
    let s = is_static(world, e);
    if s {
        static_die(world, e);
    }
    s
}

/// port: SamSite.Die — a static SAM: ClearTarget, the aim flattened to its yaw, SelfHeal invoked,
/// Dead at 0 health, Reserved1 on.
#[crate::probe::hit]
fn static_die(world: &mut World, e: Entity) {
    scan::clear_target(world, e);
    if let Some(mut s) = world.get_mut::<Sam>(e) {
        let yaw = u::euler_angles(u::look_rotation(s.current_aim_dir, v3(0.0, 1.0, 0.0))).y;
        s.current_aim_dir = u::rotate(u::euler(v3(0.0, yaw, 0.0)), u::FORWARD);
    }
    let t = repair_seconds(world);
    schedule::invoke_self_heal(world, e, t);
    set_dead(world, e, true);
    set_health(world, e, 0.0);
    set_broken(world, e, true);
}

/// port: SamSite.SelfHeal
#[crate::probe::hit]
pub fn self_heal(world: &mut World, e: Entity) {
    set_dead(world, e, false);
    let start = world.get::<crate::entity::Networkable>(e).and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id)?.start_health);
    set_health(world, e, start.unwrap_or_default());
    set_broken(world, e, false);
}

/// port: SamSite.PostServerLoad — a static SAM saved broken heals `staticrepairseconds` after
/// the load (not on a live snapshot: its invoke was pending).
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, e: Entity) {
    let live = crate::persist::live_snapshot(world) || world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    if !live && is_static(world, e) && ctx::has(world, e, RESERVED1) {
        let t = repair_seconds(world);
        schedule::invoke_self_heal(world, e, t);
    }
}
