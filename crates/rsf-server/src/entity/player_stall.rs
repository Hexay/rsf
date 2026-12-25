//! BasePlayer's tick-stall timers and the small state predicates ours doesn't model further
//! (creative, AI design; unwired), with the gesture ones.

use bevy_ecs::prelude::*;

use super::player::{Player, flags, life};
use super::player_flags::{has_player_flag, pf};
use crate::truth::gestures::{Action, Animation, GestureConfig};

/// `ConVar.AntiHack.rpcstallthreshold` / `rpcstallfade`.
const RPC_STALL_THRESHOLD: f32 = 0.8;
const RPC_STALL_FADE: f32 = 2.5;

fn time(world: &World) -> f32 {
    super::attack::attack_time(world)
}

/// port: BasePlayer.get_timeSinceLastTick — 0 before the first tick.
#[crate::probe::hit]
pub fn time_since_last_tick(world: &World, player: Entity) -> f32 {
    match world.get::<Player>(player).and_then(|p| p.last_tick_time) {
        Some(t) if t != 0.0 => time(world) - t,
        _ => 0.0,
    }
}

/// port: BasePlayer.get_timeSinceLastStall — 60 before any stall.
#[crate::probe::hit]
pub fn time_since_last_stall(world: &World, player: Entity) -> f32 {
    match world.get::<Player>(player).map_or(0.0, |p| p.last_stall_time) {
        0.0 => 60.0,
        t => time(world) - t,
    }
}

/// port: BasePlayer.get_isStalled — no tick for over `rpcstallthreshold` (dead or asleep: never, and the
/// stall time resets); stamps `lastStallTime`.
#[crate::probe::hit]
pub fn is_stalled(world: &mut World, player: Entity) -> bool {
    let (now, since) = (time(world), time_since_last_tick(world, player));
    let Some(mut p) = world.get_mut::<Player>(player) else { return false };
    if p.lifestate == life::DEAD || p.has(flags::SLEEPING) {
        p.last_stall_time = 0.0;
        return false;
    }
    let stalled = p.stall_protection_time <= 0.0 && since != 0.0 && since > RPC_STALL_THRESHOLD;
    if stalled {
        p.last_stall_time = now;
    }
    stalled
}

/// port: BasePlayer.ApplyStallProtection
/// TODO(exact): its callers, BasePortal.UsePortal (4 s) and SleepingBagCamper.PostPlayerSpawn (2 s), aren't ported.
#[crate::probe::hit]
pub fn apply_stall_protection(world: &mut World, player: Entity, time: f32) {
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.stall_protection_time = crate::math::mathf::max(time, p.stall_protection_time);
    }
}

/// UpdateConnectedStates' countdown of `stallProtectionTime`, by the frame's `deltaTime` once per admitted update.
pub fn count_protection_down(world: &mut World, players: &[Entity]) {
    let delta = world.resource::<crate::sim::SimTime>().delta;
    for &e in players {
        if let Some(mut p) = world.get_mut::<Player>(e).filter(|p| p.stall_protection_time > 0.0) {
            p.stall_protection_time -= delta;
        }
    }
}

/// port: BasePlayer.get_wasStalled — stalled now, or within `rpcstallfade` of the last stall.
#[crate::probe::hit]
pub fn was_stalled(world: &mut World, player: Entity) -> bool {
    if world.get::<Player>(player).is_some_and(|p| p.stall_protection_time <= 0.0) {
        if !is_stalled(world, player) {
            return time_since_last_stall(world, player) < RPC_STALL_FADE;
        }
        return true;
    }
    false
}

/// `lastInputTime` (0 until input arrives).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LastInputTime(pub f32);

/// port: BasePlayer.IdleTime — 0 before any input.
#[crate::probe::hit]
pub fn idle_time(world: &World, player: Entity) -> f32 {
    match world.get::<LastInputTime>(player).map_or(0.0, |t| t.0) {
        0.0 => 0.0,
        t => time(world) - t,
    }
}

/// `server.idlekick` (minutes), `idlekickmode`, `idlekickadmins`.
const IDLE_KICK: i32 = 30;
const IDLE_KICK_MODE: i32 = 1;
const IDLE_KICK_ADMINS: i32 = 0;

/// port: BasePlayer.ServerKickIdlePlayers — mode 1 only when the server is full, mode 2 always;
/// admins and developers only with `idlekickadmins`.
#[crate::probe::hit]
pub fn server_kick_idle_players(world: &mut World, players: &[Entity], available_slots: i32) {
    if IDLE_KICK <= 0 || ((available_slots > 0 || IDLE_KICK_MODE != 1) && IDLE_KICK_MODE != 2) {
        return;
    }
    for &p in players {
        let admin = super::player_flags::is_admin(world, p);
        let dev = super::player_flags::is_developer(world, p);
        if idle_time(world, p) >= (IDLE_KICK * 60) as f32 && (!admin || IDLE_KICK_ADMINS != 0) && (!dev || IDLE_KICK_ADMINS != 0)
            && let Some(conn) = world.get::<Player>(p).and_then(|x| x.owner)
        {
            crate::conn::kick_player(world, conn, &format!("Idle for {IDLE_KICK} minutes"));
        }
    }
}

/// port: BasePlayer.IsInCreativeMode — `Creative.allUsers` (default false) or the flag.
#[crate::probe::hit]
pub fn is_in_creative_mode(world: &World, player: Entity) -> bool {
    let all_users = false;
    all_users || has_player_flag(world, player, pf::CREATIVE_MODE)
}

/// port: BasePlayer.get_InGesture — a current gesture still finishing, or a looping one.
#[crate::probe::hit]
pub fn in_gesture(world: &World, player: Entity) -> bool {
    let Some(p) = world.get::<Player>(player) else { return false };
    let looping = |g: &GestureConfig| g.animation == Animation::Loop;
    p.gesture.current.as_deref().is_some_and(|g| p.gesture.finished_at - crate::determinism::start::time(world) > 0.0 || looping(g))
}

/// port: BasePlayer.get_CurrentGestureIsSurrendering
#[crate::probe::hit]
pub fn current_gesture_is_surrendering(world: &World, player: Entity) -> bool {
    in_gesture(world, player) && crate::notify::gesture::current(world, player).is_some_and(|g| g.action == Action::Surrender)
}

/// port: BasePlayer.get_IsRestrainedOrSurrendering
#[crate::probe::hit]
pub fn is_restrained_or_surrendering(world: &World, player: Entity) -> bool {
    super::player_flags::is_restrained(world, player) || current_gesture_is_surrendering(world, player)
}

/// port: BasePlayer.IsDesigningAI — `designingAIEntity != null` (never set here).
#[crate::probe::hit]
pub fn is_designing_ai(_world: &World, _player: Entity) -> bool {
    false
}

/// port: BasePlayer.get_HasActiveTelephone — `activeTelephone != null`.
#[crate::probe::hit]
pub fn has_active_telephone(_world: &World, _player: Entity) -> bool {
    // TODO(exact): needs PhoneController's `activeTelephone` link (deployable::media::phone).
    false
}

/// port: BasePlayer.NotifyGesturesNewItemEquipped — a running gesture is cancelled.
#[crate::probe::hit]
pub fn notify_gestures_new_item_equipped(world: &mut World, player: Entity) {
    if in_gesture(world, player) {
        crate::notify::gesture::cancel(world, player);
    }
}
