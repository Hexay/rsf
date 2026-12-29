//! Lights and effect machines: candles, search lights, chandeliers, fog and snow machines.

use crate::base::flags::RESERVED5;
use crate::math::cast::MonoClamp;
use bevy_ecs::prelude::*;

use super::{Timer, can_build, timer};
use crate::base::flags::ON;
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::Transform;
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::entity::sync_vars;
/// port: SpookySpeaker.SetWantsOn — through the graph (`rsf_io::spooky`).
#[crate::probe::hit]
pub fn spooky_set_wants_on(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    if let Some(id) = crate::io::node_id(world, rpc.target) {
        crate::io::with_io(world, |io| rsf_io::spooky::set_target_state(io, id, on));
    }
    Ok(())
}

/// port: StrobeLight.SetStrobe(RPCMessage) — through the graph (`rsf_io::strobe`).
#[crate::probe::hit]
pub fn strobe_set(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    if let Some(id) = crate::io::node_id(world, rpc.target) {
        crate::io::with_io(world, |io| rsf_io::strobe::set_strobe(io, id, on));
    }
    Ok(())
}

/// port: StrobeLight.SetStrobeSpeed — through the graph.
#[crate::probe::hit]
pub fn strobe_set_speed(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let speed = rpc.read().i32().or_kick(rpc)?;
    if let Some(id) = crate::io::node_id(world, rpc.target) {
        crate::io::with_io(world, |io| rsf_io::strobe::set_strobe_speed(io, id, speed));
    }
    Ok(())
}

/// port: Candle.SetWantsOn — `On` with a queued update, then the burn (`candle`).
#[crate::probe::hit]
pub fn candle_set_wants_on(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let on = rpc.read().bool().or_kick(rpc)?;
    ctx::set(world, rpc.target, ON, on);
    super::candle::update_invokes(world, rpc.target);
    Ok(())
}

/// `SearchLight.mountedPlayer`.
#[derive(Component, Debug, Clone, Copy)]
pub struct SearchLightUser(Entity);

/// port: SearchLight.RPC_UseLight — `needsBuildingPrivilegeToUse` (the deployed light's) needs
/// `CanBuild`; entering takes the light (`Reserved5`), leaving frees it.
#[crate::probe::hit]
pub fn use_light(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let enter = rpc.read().bool().or_kick(rpc)?;
    let user = world.get::<SearchLightUser>(rpc.target).map(|u| u.0);
    if enter && user.is_some() || !can_build(world, rpc.player) {
        return Ok(());
    }
    if enter {
        player_exit(world, rpc.target);
        world.entity_mut(rpc.target).insert(SearchLightUser(rpc.player));
        ctx::set(world, rpc.target, RESERVED5, true);
        ctx::invoke(world, rpc.target, timer(Timer::SearchLightTick), 0.0);
    } else {
        player_exit(world, rpc.target);
    }
    Ok(())
}

/// port: SearchLight.PlayerExit
#[crate::probe::hit]
fn player_exit(world: &mut World, e: Entity) {
    world.entity_mut(e).remove::<SearchLightUser>();
    ctx::cancel(world, e, timer(Timer::SearchLightTick));
    ctx::set(world, e, RESERVED5, false);
}

/// port: SearchLight.IsMounted — a `SearchLightUser`.
#[crate::probe::hit]
pub fn is_mounted(world: &World, e: Entity) -> bool {
    world.get::<SearchLightUser>(e).is_some()
}

/// port: SearchLight.Update — this tick, scheduled only while a user holds the light.
/// port: SearchLight.MountedUpdate — every frame while used: the user gone, asleep, dead,
/// wounded or 2 m off frees it, else the aim moves (a queued update).
#[crate::probe::hit]
pub fn search_light_tick(world: &mut World, e: Entity) {
    let Some(SearchLightUser(p)) = world.get::<SearchLightUser>(e).copied() else {
        return;
    };
    let pos = |x: Entity| world.get::<Transform>(x).map(|t| t.position);
    let near = match (pos(p), pos(e)) {
        (Some(a), Some(b)) => {
            let (dx, dy, dz) = (a.x - b.x, a.y - b.y, a.z - b.z);
            (dx * dx + dy * dy + dz * dz).sqrt() <= 2.0
        }
        _ => false,
    };
    if world.get_entity(p).is_err() || !near || !crate::base::door::can_interact(world, p, false) {
        player_exit(world, e);
        return;
    }
    super::search_light_aim::aim_at_user_forward(world, e, p);
    ctx::update(world, e);
    ctx::invoke(world, e, timer(Timer::SearchLightTick), 0.0);
}

fn length_layout(b: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

/// `Chandelier.ChandelierLength`, a sync var.
pub fn chandelier_length(world: &World, e: Entity) -> f32 {
    sync_vars::bytes(world, e).and_then(|b| b.get(..4)?.try_into().ok()).map_or(0.0, f32::from_le_bytes)
}

/// A new chandelier's sync var bytes, at 0.
pub(super) fn chandelier_init(world: &mut World, e: Entity) {
    if ctx::is(world, e, "Chandelier")
        && let Some(b) = world.get_mut::<Restored>(e).and_then(|r| r.into_inner().0.base_entity.as_mut())
        && b.sync_vars.as_ref().is_none_or(|v| v.len() < 4)
    {
        b.sync_vars = Some(vec![0; 4]);
    }
}

const CHANDELIER_MIN: f32 = 0.0;
const CHANDELIER_MAX: f32 = 5.0;
const CHANDELIER_STEP: f32 = 0.25;
const CHANDELIER_FX: &str = "assets/prefabs/deployable/playerioents/lights/cozypack/chandelier/effects/chandelier-adjust-height.prefab";

/// port: Chandelier.SERVER_AdjustChandelierLength — `CanBuild`, within 3 m of the body; at the
/// maximum a "chandelier.blocked" toast; the new length (a sync var, no `Entities` update) plays
/// the adjust effect.
// TODO(exact): the OBB sweep for blocking objects; the body's lerp to its length (`ServerTick`), read by the distance check.
#[crate::probe::hit]
pub fn adjust_chandelier(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    let length = chandelier_length(world, e);
    let Some(tf) = world.get::<Transform>(e).copied() else { return Ok(()) };
    let body = rsf_physics::v3(tf.position.x, tf.position.y - length, tf.position.z);
    if !can_build(world, rpc.player) || crate::entity::bounds::distance(world, rpc.player, body) > 3.0 {
        return Ok(());
    }
    let shorten = rpc.read().bool().or_kick(rpc)?;
    if !shorten && length >= CHANDELIER_MAX {
        ctx::toast(world, rpc.player, 5, "chandelier.blocked", "Cannot extend through solid objects");
        return Ok(());
    }
    if shorten && length == CHANDELIER_MIN {
        return Ok(());
    }
    let step = if shorten { -CHANDELIER_STEP } else { CHANDELIER_STEP };
    let new = (length + step).mono_clamp(CHANDELIER_MIN, CHANDELIER_MAX);
    if new != length {
        if let Some(b) = sync_vars::bytes_mut(world, e).filter(|b| b.len() >= 4) {
            b[..4].copy_from_slice(&new.to_le_bytes());
            sync_vars::queue(world, e, 0, length_layout);
        }
        let zero = rsf_physics::v3(0.0, 0.0, 0.0);
        crate::combat::effects::run_at(world, CHANDELIER_FX, tf.position.into(), zero, 0);
    }
    Ok(())
}

/// port: FogMachine.SetFogOn — idle, fuelled (`rsf_io::fog::switch`) and `CanBuild`.
#[crate::probe::hit]
pub fn fog_on(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_build(world, rpc.player) {
        crate::io::fog::switch(world, rpc.target, true);
    }
    Ok(())
}

/// port: FogMachine.SetFogOff
#[crate::probe::hit]
pub fn fog_off(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if ctx::has(world, rpc.target, ON) && can_build(world, rpc.player) {
        crate::io::fog::switch(world, rpc.target, false);
    }
    Ok(())
}

/// port: FogMachine.SetMotionDetection's read and `CanBuild` (the body: `rsf_io::fog`).
#[crate::probe::hit]
pub fn fog_motion(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let detect = rpc.read().bool().or_kick(rpc)?;
    if can_build(world, rpc.player)
        && let Some(id) = crate::io::node_id(world, rpc.target)
    {
        crate::io::queues::with_env(world, |io, env| rsf_io::fog::set_motion_detection(io, env, id, detect));
    }
    Ok(())
}
