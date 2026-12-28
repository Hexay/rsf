//! `BasePlayer.RequestJoinGesture`: joining another player's interactive gesture, and the
//! rock-paper-scissors game that follows (`MonitorRPSGame`).

use bevy_ecs::prelude::*;

use super::gesture::{self, Source, current};
use super::rpc_to_player;
use crate::combat::{state::is_dead, wounded::is_wounded};
use crate::entity::invoke_handler::{InvokeHandler, cancel_invoke, invoke_randomized};
use crate::entity::player::Player;
use crate::entity::player_flags::{is_bot, pf::WAITING_FOR_GESTURE_INTERACTION};
use crate::entity::rpc::rpc_to_group;
use crate::entity::rpc_server::RpcError;
use crate::entity::sash::set_player_flag;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::rpc_surface::{Guard, guards::test};
use crate::truth::gestures::Action;

/// `RequestJoinGesture` (`RPC_Server.IsVisible(3)`).
pub const REQUEST_JOIN_GESTURE: u32 = 56_793_194;
/// `SelectedRPSOption` (`RPC_Server.FromOwner`).
pub const SELECTED_RPS_OPTION: u32 = 1_777_651_896;

const MONITOR: &str = "BasePlayer.MonitorRPSGame";
const BOT_PICK: &str = "BasePlayer.BotRPSRandomise";
const CANCEL: &str = "BasePlayer.Server_CancelGesture";
/// `PromptToPickRPSHand`'s argument; MonitorRPSGame gives up past the same 10 s.
const PICK_SECONDS: f32 = 10.0;
const NO_PICK: i32 = -1;

/// A player's rock-paper-scissors fields, server only.
#[derive(Debug, Clone)]
pub struct Rps {
    /// `rpsTarget`
    target: u64,
    /// `selectedRpsOption`
    picked: i32,
    /// `interactiveGestureStartTime`, as the `Time.time` it was reset at.
    started_at: f32,
    /// The three invokes without lockstep's handler.
    monitoring: bool,
    bot_pick_at: Option<f32>,
    cancel_at: Option<f32>,
}

impl Default for Rps {
    fn default() -> Self {
        Self { target: 0, picked: NO_PICK, started_at: 0.0, monitoring: false, bot_pick_at: None, cancel_at: None }
    }
}

impl Rps {
    /// An invoke has something to do by `now`.
    pub fn due(&self, now: f32) -> bool {
        self.monitoring || past(self.bot_pick_at, now) || past(self.cancel_at, now)
    }
}

fn past(at: Option<f32>, now: f32) -> bool {
    at.is_some_and(|t| t <= now)
}

/// `RPSWinState`
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Win = 0,
    Loss = 1,
    Draw = 2,
}

fn rps(world: &mut World, player: Entity, f: impl FnOnce(&mut Rps)) {
    if let Some(mut p) = world.get_mut::<Player>(player) {
        f(&mut p.gesture.rps);
    }
}

/// `BaseNetworkable.serverEntities.Find(uid) as BasePlayer`
fn find_player(world: &World, uid: u64) -> Option<Entity> {
    let e = *world.resource::<NetIndex>().0.get(&NetId(uid))?;
    world.get::<Player>(e).map(|_| e)
}

/// port: BasePlayer.RequestJoinGesture (guard IsVisible(3)) — `host`: whose gesture it is. `false`: not a player.
#[crate::probe::hit]
pub fn rpc_join(world: &mut World, sender: Entity, host: Entity, args: &[u8]) -> Result<bool, RpcError> {
    if world.get::<Player>(host).is_none() {
        return Ok(false);
    }
    if !test(world, sender, host, REQUEST_JOIN_GESTURE, Guard::IsVisible(3.0)) {
        tracing::debug!(target: "rsf_server::validate", "RequestJoinGesture: IsVisible(3)");
        return Ok(true);
    }
    let uid = u64::from_le_bytes(*args.first_chunk::<8>().ok_or(RpcError::InHandler("RequestJoinGesture"))?);
    let guest = find_player(world, uid);
    let waiting = world.get::<Player>(host).is_some_and(|p| p.has(WAITING_FOR_GESTURE_INTERACTION));
    if !waiting || !crate::entity::player_stall::in_gesture(world, host) {
        return Ok(true);
    }
    let Some(action) = current(world, host).map(|g| g.action) else { return Ok(true) };
    let now = crate::determinism::start::time(world);
    rps(world, host, |r| r.started_at = now);
    if guest != Some(sender) {
        return Ok(true);
    }
    set_player_flag(world, host, WAITING_FOR_GESTURE_INTERACTION, false);
    if action == Action::RockPaperScissors {
        start_game(world, host, sender, uid);
    }
    Ok(true)
}

fn start_game(world: &mut World, host: Entity, guest: Entity, guest_uid: u64) {
    let host_uid = world.get::<Networkable>(host).map_or(0, |n| n.id.0);
    rps(world, host, |r| r.target = guest_uid);
    rps(world, guest, |r| r.target = host_uid);
    let game = world.resource::<crate::truth::Prefabs>().scriptables.gestures.convar_name_to_gesture("rps").cloned();
    if let Some(g) = game {
        gesture::start(world, guest, g, Source::ServerAction, false);
    }
    for to in [guest, host] {
        rpc_to_player(world, host, to, "PromptToPickRPSHand", PICK_SECONDS.to_le_bytes().to_vec());
    }
    for bot in [guest, host] {
        if is_bot(world, bot) {
            later(world, bot, BOT_PICK, 2.0, |r, at| r.bot_pick_at = Some(at));
        }
    }
    if !world.contains_resource::<InvokeHandler>() {
        rps(world, host, |r| r.monitoring = true);
    }
    invoke_randomized(world, host, MONITOR, 0.0, 0.0, 0.0);
}

/// `Invoke(method, delay)`; `set` keeps its time without lockstep's handler.
fn later(world: &mut World, player: Entity, method: &'static str, delay: f32, set: impl FnOnce(&mut Rps, f32)) {
    if !world.contains_resource::<InvokeHandler>() {
        let at = crate::determinism::start::time(world) + delay;
        rps(world, player, |r| set(r, at));
    }
    invoke_randomized(world, player, method, delay, -1.0, 0.0);
}

/// port: BasePlayer.BotRPSRandomise
#[crate::probe::hit]
fn bot_pick(world: &mut World, player: Entity) {
    let pick = crate::rand::range_int(world, BOT_PICK, 0, 3);
    rps(world, player, |r| r.picked = pick);
}

/// port: BasePlayer.SelectedRPSOption (guard FromOwner)
#[crate::probe::hit]
pub fn rpc_selected(world: &mut World, player: Entity, args: &[u8]) -> Result<(), RpcError> {
    let pick = i32::from_le_bytes(*args.first_chunk::<4>().ok_or(RpcError::InHandler("SelectedRPSOption"))?);
    rps(world, player, |r| r.picked = pick);
    Ok(())
}

fn stop_monitor(world: &mut World, player: Entity) {
    rps(world, player, |r| r.monitoring = false);
    cancel_invoke(world, player, MONITOR);
}

/// port: BasePlayer.MonitorRPSGame — a game given up still has its result sent if both had picked.
#[crate::probe::hit]
fn monitor(world: &mut World, player: Entity) {
    let Some(r) = world.get::<Player>(player).map(|p| p.gesture.rps.clone()) else { return };
    let other = find_player(world, r.target);
    let apart = other.is_none_or(|o| {
        crate::entity::base_misc_port::distance_to(world, player, o) > 5.0
            || [player, o].iter().any(|&p| is_wounded(world, p) || is_dead(world, p))
    });
    if apart || crate::determinism::start::time(world) - r.started_at > PICK_SECONDS {
        for p in [Some(player), other].into_iter().flatten() {
            rpc_to_player(world, player, p, "CancelRPSGame", Vec::new());
            gesture::cancel(world, p);
        }
        stop_monitor(world, player);
    }
    let Some(other) = other else { return };
    let theirs = world.get::<Player>(other).map_or(NO_PICK, |p| p.gesture.rps.picked);
    if theirs == NO_PICK || r.picked == NO_PICK {
        return;
    }
    let (mine, opposite) = outcome(r.picked, theirs);
    result(world, player, mine, r.picked);
    result(world, other, opposite, theirs);
    for p in [other, player] {
        rps(world, p, |r| (r.picked, r.target) = (NO_PICK, 0));
    }
    stop_monitor(world, player);
    let delay = if mine == Outcome::Draw { 2.5 } else { 5.0 };
    for p in [player, other] {
        later(world, p, CANCEL, delay, |r, at| r.cancel_at = Some(at));
    }
}

/// The outcome of `mine` against `theirs`, and its `Opposite`: 0 beats 2, 1 beats 0, 2 beats 1, any other pair
/// (a client may send any number) is a loss.
fn outcome(mine: i32, theirs: i32) -> (Outcome, Outcome) {
    if mine == theirs {
        (Outcome::Draw, Outcome::Draw)
    } else if matches!((mine, theirs), (0, 2) | (1, 0) | (2, 1)) {
        (Outcome::Win, Outcome::Loss)
    } else {
        (Outcome::Loss, Outcome::Win)
    }
}

fn result(world: &mut World, player: Entity, outcome: Outcome, pick: i32) {
    let name = world.resource::<crate::truth::StringPool>().get("OnRPSResult");
    rpc_to_group(world, player, name, [(outcome as i32).to_le_bytes(), pick.to_le_bytes()].concat());
}

/// Lockstep's invokes of the game; `false` when `method` is none of them.
pub fn run_method(world: &mut World, player: Entity, method: &str) -> bool {
    match method {
        MONITOR => monitor(world, player),
        BOT_PICK => bot_pick(world, player),
        CANCEL => gesture::cancel(world, player),
        _ => return false,
    }
    true
}

/// The invokes due by `now` without lockstep's handler.
pub fn run_due(world: &mut World, player: Entity, now: f32) {
    let Some(r) = world.get::<Player>(player).map(|p| p.gesture.rps.clone()) else { return };
    if past(r.bot_pick_at, now) {
        rps(world, player, |r| r.bot_pick_at = None);
        bot_pick(world, player);
    }
    if r.monitoring {
        monitor(world, player);
    }
    if past(r.cancel_at, now) {
        rps(world, player, |r| r.cancel_at = None);
        gesture::cancel(world, player);
    }
}
