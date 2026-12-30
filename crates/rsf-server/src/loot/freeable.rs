//! `FreeableLootContainer` (the underwater crates): tied down (Reserved8) it can't be looted; the
//! 6 s untie timer or hits with a rope-cutting knife release it.

use bevy_ecs::prelude::*;

use crate::base::flags::{self, RESERVED8};
use crate::combat::hit::HitInfo;
use crate::combat::{hurt, max_health::max_health};
use crate::deployable::ctx::{self, Rpc};
use crate::deployable::small::entities_port::{freeable_get_rb, freeable_server_init};
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::rpc_server::RpcError;

/// `untieTime`.
const UNTIE_TIME: f32 = 6.0;
/// `antihack.rpc_timer_forgiveness` (default; not a convar here yet).
const RPC_TIMER_FORGIVENESS: f32 = 1.0;
/// `BaseEntity.PositionTickRate`.
const POSITION_TICK_RATE: f32 = 0.1;
/// `BaseMission.MissionEventType.FREE_CRATE`.
const FREE_CRATE: i32 = 5;

/// `FreeableLootContainer`'s own fields, inserted at ServerInit only.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Freeable {
    /// `rb.isKinematic`.
    kinematic: bool,
    start_untie_time: f32,
}

crate::part_fields!(Freeable {
    "startUntieTime" => |f| f.start_untie_time;
});

pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "FreeableLootContainer") {
        return;
    }
    let mut f = Freeable::default();
    // skinOverride is 0 on both prefabs
    freeable_server_init(&mut f.kinematic, 0);
    world.entity_mut(e).insert(f);
}

/// `buoyancy.buoyancyScale` as `Release` sets it (the prefabs' is 0).
pub const UNTIED_BUOYANCY: f32 = 1.0;

/// `Release` ran: its Rigidbody isn't kinematic. A loaded crate's is again, tied down or not (`ServerInit`).
pub fn untied(world: &World, e: Entity) -> bool {
    world.get::<Freeable>(e).is_some_and(|f| !f.kinematic)
}

/// port: FreeableLootContainer.IsTiedDown
#[crate::probe::hit]
pub fn is_tied_down(world: &World, e: Entity) -> bool {
    flags::has(world, e, RESERVED8)
}

/// port: FreeableLootContainer.RPC_FreeCrateTimer (guard MaxDistance(3))
#[crate::probe::hit]
pub fn rpc_free_crate_timer(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if is_tied_down(world, rpc.target) {
        let now = crate::sim::realtime(world);
        if let Some(mut f) = world.get_mut::<Freeable>(rpc.target) {
            f.start_untie_time = now;
        }
    }
    Ok(())
}

/// port: FreeableLootContainer.RPC_FreeCrate (guard MaxDistance(3))
#[crate::probe::hit]
pub fn rpc_free_crate(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let Some(start) = world.get::<Freeable>(rpc.target).map(|f| f.start_untie_time) else { return Ok(()) };
    let off = (start + UNTIE_TIME - crate::sim::realtime(world)).abs();
    if is_tied_down(world, rpc.target) && off <= RPC_TIMER_FORGIVENESS {
        release(world, rpc.target, Some(rpc.player));
    }
    Ok(())
}

/// port: FreeableLootContainer.Release — `freedEffect` is unset on both prefabs.
#[crate::probe::hit]
fn release(world: &mut World, e: Entity, player: Option<Entity>) {
    if let Some(mut f) = world.get_mut::<Freeable>(e) {
        *freeable_get_rb(&mut f.kinematic) = false;
    }
    // TODO(exact): without PhysX the crate stays put
    #[cfg(feature = "physx")]
    crate::item_physics::physx::boat::joins_at_rest(world, e);
    flags::set(world, e, RESERVED8, false);
    crate::item_physics::net_position::toggle_on(world, e);
    let (method, initial, repeat, random) = crate::determinism::start_list::position_tick(POSITION_TICK_RATE);
    invoke_randomized(world, e, method, initial, repeat, random);
    let id = ctx::net_id(world, e);
    if let Some(p) = player
        && !crate::entity::hierarchy_port::is_npc(world, p)
        && crate::clans::tracker::is_connected(world, p)
    {
        crate::entity::player_missions::process_mission_event_net(world, p, FREE_CRATE, id, 1.0);
    }
}

/// port: FreeableLootContainer.OnAttacked — before the base's: each hit with a `canUntieCrates`
/// melee weapon costs a tied crate 1 health; at 0 it is released at full health.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    let cuts = info
        .weapon
        .and_then(|w| ctx::prefab(world, w))
        .and_then(|p| p.fields.melee.as_ref())
        .is_some_and(|m| m.can_untie_crates);
    if !cuts || world.get::<Freeable>(e).is_none() || !is_tied_down(world, e) {
        return;
    }
    let Some(health) = world.get::<hurt::Combat>(e).map(|c| c.health) else { return };
    let max = max_health(world, e);
    let left = (health - 1.0).max(0.0);
    hurt::set_health(world, e, left);
    info.did_gather = true;
    if left <= 0.0 {
        hurt::set_health(world, e, max);
        let by = info.initiator.filter(|&p| world.get::<crate::entity::player::Player>(p).is_some());
        release(world, e, by);
    }
}
