//! `BasePlayer` gestures: starting one, what refuses it, what ends it. The predicates other systems ask
//! (`InGesture`, `CurrentGestureIsSurrendering`) are in `entity::player_stall`.

use std::sync::Arc;

use bevy_ecs::prelude::*;

use super::gesture_rules::{can_be_used_by, is_gesture_blocked, is_owned_by, monitor_stops};
use crate::entity::NetworkDirty;
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke_handler::{InvokeHandler, cancel_invoke, invoke_randomized};
use crate::entity::player::Player;
use crate::entity::player_flags::pf::WAITING_FOR_GESTURE_INTERACTION;
use crate::entity::rpc::rpc_to_group;
use crate::entity::rpc_server::{RpcError, calls_per_second};
use crate::entity::sash::set_player_flag;
use crate::item::{ItemContainer, container_flags};
use crate::truth::gestures::{Action, Animation, GestureConfig};

/// `Server_StartGesture` (`RPC_Server.FromOwner`, `CallsPerSecond(1)`).
pub const SERVER_START_GESTURE: u32 = 1_572_722_245;
/// `Server_CancelGesture` (`RPC_Server.FromOwner`, `CallsPerSecond(10)`).
pub const SERVER_CANCEL_GESTURE: u32 = 1_005_040_107;

const TIMEOUT: &str = "BasePlayer.TimeoutGestureServer";
const MONITOR: &str = "BasePlayer.MonitorLoopingGesture";

/// A player's gesture fields, server only.
#[derive(Debug, Clone, Default)]
pub struct Gesture {
    /// `currentGesture`
    pub current: Option<Arc<GestureConfig>>,
    /// `gestureFinishedTime`, as the `Time.time` it ends at.
    pub finished_at: f32,
    /// `blockHeldInputTimer`, as the `Time.time` it was reset at; the server never reads it.
    pub block_held_input_timer: f32,
    /// The two invokes without lockstep's handler.
    timeout_at: Option<f32>,
    monitoring: bool,
    pub(super) rps: super::gesture_rps::Rps,
}

/// `GestureStartSource`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    ServerAction,
    Player,
}

pub fn current(world: &World, player: Entity) -> Option<&Arc<GestureConfig>> {
    world.get::<Player>(player)?.gesture.current.as_ref()
}

/// port: BasePlayer.Server_StartGesture(RPCMessage)
#[crate::probe::hit]
pub fn rpc_start(world: &mut World, player: Entity, args: &[u8]) -> Result<(), RpcError> {
    if !calls_per_second(world, player, SERVER_START_GESTURE, 1) || is_gesture_blocked(world, player) {
        return Ok(());
    }
    let id = args.first_chunk::<4>().ok_or(RpcError::InHandler("Server_StartGesture"))?;
    start_by_id(world, player, u32::from_le_bytes(*id), Source::Player, false);
    Ok(())
}

/// port: BasePlayer.Server_StartGesture(UInt32,GestureStartSource,Boolean)
#[crate::probe::hit]
pub fn start_by_id(world: &mut World, player: Entity, id: u32, source: Source, bypass_ownership: bool) {
    let prefabs = world.resource::<crate::truth::Prefabs>();
    if let Some(g) = prefabs.scriptables.gestures.id_to_gesture(id).cloned() {
        start(world, player, g, source, bypass_ownership);
    }
}

/// port: BasePlayer.Server_StartGesture(String,GestureStartSource,Boolean)
#[crate::probe::hit]
pub fn start_by_name(world: &mut World, player: Entity, name: &str, source: Source, bypass_ownership: bool) {
    let prefabs = world.resource::<crate::truth::Prefabs>();
    if let Some(g) = prefabs.scriptables.gestures.convar_name_to_gesture(name).cloned() {
        start(world, player, g, source, bypass_ownership);
    }
}

/// port: BasePlayer.Server_StartGesture(GestureConfig,GestureStartSource,Boolean)
/// TODO: `waved_at_players` (ShowNameTag) and `NotifyDanceStarted` (DanceAchievement), Steam stats only.
#[crate::probe::hit]
pub(crate) fn start(world: &mut World, player: Entity, g: Arc<GestureConfig>, source: Source, bypass_ownership: bool) {
    let by_player = source == Source::Player;
    if g.hide_in_wheel && by_player && !crate::conn::convars::flag(world, "server.cinematic", false)
        || !bypass_ownership && by_player && !is_owned_by(world, player, &g)
        || !can_be_used_by(world, player, &g)
    {
        return;
    }
    let looping = g.animation == Animation::Loop;
    let now = crate::determinism::start::time(world);
    let lockstep = world.contains_resource::<InvokeHandler>();
    if let Some(mut p) = world.get_mut::<Player>(player) {
        if !lockstep {
            if looping {
                p.gesture.monitoring = true;
            } else {
                p.gesture.timeout_at = Some(now + g.duration);
            }
        }
        p.gesture.finished_at = now + g.duration;
        p.gesture.current = Some(g.clone());
    } else if looping || !crate::npc::is(world, player) {
        // TODO(exact): an NPC's `currentGesture` isn't kept; the one gesture vanilla starts on one is a keeper's one-shot
        return;
    }
    if looping {
        invoke_randomized(world, player, MONITOR, 0.0, 0.0, 0.0);
    } else {
        invoke_randomized(world, player, TIMEOUT, g.duration, -1.0, 0.0);
    }
    let name = world.resource::<crate::truth::StringPool>().get("Client_StartGesture");
    rpc_to_group(world, player, name, g.id.to_le_bytes().to_vec());
    let human = !crate::entity::hierarchy_port::is_npc(world, player) && !crate::entity::player_flags::is_bot(world, player);
    if human && g.action == Action::Surrender {
        set_locked_by_restraint(world, player, true);
    }
    if by_player && g.multiplayer {
        set_player_flag(world, player, WAITING_FOR_GESTURE_INTERACTION, true);
    }
    if looping {
        world.entity_mut(player).insert(NetworkDirty);
    }
}

/// The RPC: rate-limited on the player's history, then [`cancel`].
pub fn rpc_cancel(world: &mut World, player: Entity) {
    if calls_per_second(world, player, SERVER_CANCEL_GESTURE, 10) {
        cancel(world, player);
    }
}

/// port: BasePlayer.Server_CancelGesture — `Client_RemoteCancelledGesture` goes out whether or not a
/// gesture runs.
#[crate::probe::hit]
pub fn cancel(world: &mut World, player: Entity) {
    let surrendering = current(world, player).is_some_and(|g| g.action == Action::Surrender);
    if surrendering && !crate::weapons::handcuffs::holds_locked(world, player) {
        set_locked_by_restraint(world, player, false);
    }
    let now = crate::determinism::start::time(world);
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.gesture.current = None;
        p.gesture.block_held_input_timer = now;
        p.gesture.monitoring = false;
        p.gesture.timeout_at = None;
    }
    set_player_flag(world, player, WAITING_FOR_GESTURE_INTERACTION, false);
    let name = world.resource::<crate::truth::StringPool>().get("Client_RemoteCancelledGesture");
    rpc_to_group(world, player, name, Vec::new());
    cancel_invoke(world, player, MONITOR);
    cancel_invoke(world, player, TIMEOUT);
}

/// port: BasePlayer.TimeoutGestureServer
#[crate::probe::hit]
fn timeout(world: &mut World, player: Entity) {
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.gesture.current = None;
        p.gesture.timeout_at = None;
    }
}

/// port: BasePlayer.MonitorLoopingGesture
#[crate::probe::hit]
fn monitor_looping(world: &mut World, player: Entity) {
    if monitor_stops(world, player) {
        cancel(world, player);
    }
}

/// Lockstep's gesture invokes; `false` when `method` is neither.
pub fn run_method(world: &mut World, player: Entity, method: &str) -> bool {
    match method {
        TIMEOUT => timeout(world, player),
        MONITOR => monitor_looping(world, player),
        _ => return super::gesture_rps::run_method(world, player, method),
    }
    true
}

/// The invokes without lockstep's handler, each frame at LateUpdate.
pub fn late_update(world: &mut World) {
    if world.contains_resource::<InvokeHandler>() {
        return;
    }
    let now = crate::determinism::start::time(world);
    let mut due: Vec<(u64, Entity, bool)> =
        crate::entity::net_cached::with_query::<(Entity, &Player, &crate::entity::Networkable), (), _>(world, |q, w| {
            q.iter(w)
                .filter_map(|(e, p, n)| {
                    let over = p.gesture.timeout_at.is_some_and(|t| t <= now);
                    (over || p.gesture.monitoring || p.gesture.rps.due(now)).then_some((n.id.0, e, over))
                })
                .collect()
        });
    due.sort_unstable();
    for (_, e, over) in due {
        if over {
            timeout(world, e);
        }
        if world.get::<Player>(e).is_some_and(|p| p.gesture.monitoring) {
            monitor_looping(world, e);
        }
        super::gesture_rps::run_due(world, e, now);
    }
}

/// port: PlayerInventory.SetLockedByRestraint — main, wear, belt, then the backpack's contents, each
/// with its items' own containers.
#[crate::probe::hit]
pub fn set_locked_by_restraint(world: &mut World, player: Entity, locked: bool) {
    use crate::item::{container::BACKPACK_SLOT, moves};
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else { return };
    let all = &mut inv.containers.0;
    for c in [moves::MAIN, moves::WEAR, moves::BELT] {
        lock_with_sub_items(&mut all[c], locked);
    }
    let wear = &mut all[moves::WEAR];
    if let Some(slot) = wear.slot(BACKPACK_SLOT)
        && let Some(pack) = wear.items[slot].contents.as_deref_mut()
    {
        lock_with_sub_items(pack, locked);
    }
}

/// `ItemContainer.SetLocked(locked, lockSubItems: true)`.
pub fn lock_with_sub_items(c: &mut ItemContainer, locked: bool) {
    set_locked(c, locked);
    for contents in c.items.iter_mut().filter_map(|i| i.contents.as_deref_mut()) {
        set_locked(contents, locked);
    }
}

/// `ItemContainer.SetLocked(locked)`.
pub(crate) fn set_locked(c: &mut ItemContainer, locked: bool) {
    let flag = container_flags::IS_LOCKED;
    c.flags = if locked { c.flags | flag } else { c.flags & !flag };
    c.dirty = true;
}
