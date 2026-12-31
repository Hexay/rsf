//! Boat engines (`rsf-vehicle` `boat`): the engine toggle RPC and BoatAI's calls.

use bevy_ecs::prelude::*;
use rsf_vehicle::Kind;

use super::{Engine, with_engine};
use crate::base::flags;

/// `MotorRowboat.EngineToggle` on `e`; `false` when it has no boat engine.
pub fn boat_engine_toggle(world: &mut World, e: Entity, wants_on: bool) -> bool {
    with_engine(world, e, |env, v| rsf_vehicle::boat::engine_toggle(env, v, wants_on)).is_some()
}

/// `DetermineIfStationary` of a boat (MotorRowboat's: slow, not asleep) or submarine; `None` for others and where a
/// replay's snapshots decide (`track_pins`).
pub fn stationary(world: &World, e: Entity) -> Option<bool> {
    let class = crate::vehicle::prefab(world, e)?;
    let motor = class.is("MotorRowboat");
    if !(motor || class.is("Kayak") || class.is("BaseSubmarine"))
        || world.get::<crate::vehicle::track::Track>(e).is_some()
        || world.get::<crate::vehicle::track_pins::StationaryPins>(e).is_some()
    {
        return None;
    }
    let mounted = crate::vehicle::mountable_port::is_mounted(world, e);
    if motor {
        let v = crate::vehicle::base_vehicle::local_velocity_server(world, e);
        return Some(rsf_vehicle::boat_port::rowboat_determine_if_stationary([v.x, v.y, v.z], mounted));
    }
    #[cfg(feature = "physx")]
    if let Some((_, asleep)) = crate::item_physics::physx::push::motion(world, e) {
        return Some(asleep && !mounted);
    }
    // no body of ours moves it
    Some(!mounted)
}

/// port: MotorRowboat.RPC_EngineToggle — the driver's wanted state (off in a dry dock: parented)
/// when it differs from `On`; `false` for another RPC.
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &rsf_net::RpcMessage) -> Result<bool, crate::entity::rpc_server::RpcError> {
    if msg.name_id == world.resource::<crate::truth::StringPool>().get("EngineSwitch") {
        return balloon_engine_switch(world, player, target, msg);
    }
    if msg.name_id != world.resource::<crate::truth::StringPool>().get("RPC_EngineToggle")
        || !world.get::<Engine>(target).is_some_and(|en| matches!(en.0.kind, Kind::Rowboat | Kind::Rhib))
    {
        return Ok(false);
    }
    let wants = rsf_net::NetReader::new(&msg.args).bool()? && crate::vehicle::parent_of(world, target).is_none();
    if crate::vehicle::loot::driver_of(world, target) == Some(player) && wants != flags::has(world, target, flags::ON) {
        boat_engine_toggle(world, target, wants);
    }
    Ok(true)
}

/// port: HotAirBalloon.EngineSwitch's RPC (`IsVisible(3)`, the bit = wanted `On`); `false` when
/// `target` is no balloon.
#[crate::probe::hit]
fn balloon_engine_switch(world: &mut World, player: Entity, target: Entity, msg: &rsf_net::RpcMessage) -> Result<bool, crate::entity::rpc_server::RpcError> {
    if !world.get::<Engine>(target).is_some_and(|en| en.0.kind == Kind::Balloon) {
        return Ok(false);
    }
    if !crate::rpc_surface::guards::test(world, player, target, msg.name_id, crate::rpc_surface::Guard::IsVisible(3.0)) {
        tracing::debug!(target: "rsf_server::validate", "EngineSwitch: attribute guard");
        return Ok(true);
    }
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnHotAirBalloonToggle, target, player) {
        return Ok(true);
    }
    let on = rsf_net::NetReader::new(&msg.args).bool()?;
    with_engine(world, target, |env, v| rsf_vehicle::balloon::engine_switch(env, v, on));
    Ok(true)
}

/// The `ScheduleOff` invoke on balloon `e`.
pub fn balloon_schedule_off(world: &mut World, e: Entity) {
    with_engine(world, e, |env, v| rsf_vehicle::balloon::schedule_off(env, v));
}

/// `MotorRowboat.DriverHeartbeat` on `e`.
pub fn boat_ai_heartbeat(world: &mut World, e: Entity) {
    with_engine(world, e, |env, v| rsf_vehicle::boat::driver_heartbeat(env, v));
}

/// `BoatAI.StartEngine` on `e` while it is off; `false` when it has no boat engine.
pub fn boat_ai_start_engine(world: &mut World, e: Entity) -> bool {
    with_engine(world, e, |env, v| rsf_vehicle::boat::ai_start_engine(env, v)).is_some()
}

/// BoatAI's writes to `e`'s `steering` and `gasPedal`.
pub fn boat_ai_input(world: &mut World, e: Entity, steering: f32, gas: f32) {
    if let Some(mut en) = world.get_mut::<Engine>(e) {
        (en.0.boat.steering, en.0.boat.gas_pedal) = (steering, gas);
    }
}

/// `BoatAI.StopEngine` on `e`.
pub fn boat_ai_stop_engine(world: &mut World, e: Entity) {
    with_engine(world, e, |env, v| rsf_vehicle::boat::ai_stop_engine(env, v));
}

/// port: HotAirBalloon.Load — `inflationLevel` and `sinceLastBlast` from a restored record;
/// spawned: none, `sinceLastBlast` counting from vanilla's zero time.
#[crate::probe::hit]
pub(super) fn balloon_loaded(world: &World, e: Entity) -> rsf_vehicle::balloon::Balloon {
    let rec = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.hot_air_balloon.as_deref());
    let (inflation, last_blast) = match rec {
        Some(h) => (h.inflation_amount, crate::determinism::start::time(world) - h.since_last_blast),
        None => (0.0, super::vanilla_time_zero(world)),
    };
    // ServerInit's `avgTerrainHeight`
    let at = crate::entity::bounds::world_frame(world, e).0;
    let avg_terrain = world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(at.x, at.z));
    rsf_vehicle::balloon::Balloon { inflation, last_blast, avg_terrain, ..Default::default() }
}

/// port: HotAirBalloon.Save's `inflationAmount` and `sinceLastBlast` (PassedSince the save's
/// time), for a balloon ours runs; after `persist::clocks::advance`, which moves a record's.
#[crate::probe::hit]
pub fn save_balloon(world: &World, e: Entity, time: f32, msg: &mut rsf_proto::generated::protobuf::Entity) {
    let Some(b) = world.get::<Engine>(e).filter(|en| en.0.kind == Kind::Balloon).map(|en| en.0.balloon) else { return };
    let h = msg.hot_air_balloon.get_or_insert_with(Default::default);
    h.inflation_amount = b.inflation;
    h.since_last_blast = time - b.last_blast;
}

/// BoatAI's write to `e`'s `gasPedal` alone.
pub fn boat_ai_gas(world: &mut World, e: Entity, gas: f32) {
    if let Some(mut en) = world.get_mut::<Engine>(e) {
        en.0.boat.gas_pedal = gas;
    }
}
