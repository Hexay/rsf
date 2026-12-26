//! A wounded player at a door: the client announces the slow open or close, and the door's RPC then works from
//! 2.5 s after it until the announcement times out (`woundedOpens` / `woundedCloses`).

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use super::door_model::DoorState;
use crate::entity::invoke_handler::{InvokeHandler, invoke_closure};
use crate::entity::rpc_server::RpcError;
use crate::rpc_surface::dispatch;

pub const RPC_NOTIFY_OPEN: u32 = 3_730_851_545;
pub const RPC_NOTIFY_CLOSE: u32 = 3_672_787_865;
const OPEN_TIMEOUT: &str = "Door.<Server_NotifyWoundedOpen>b__104_0";
const CLOSE_TIMEOUT: &str = "Door.<Server_NotifyWoundedClose>b__106_0";
const TIMEOUT: f32 = 5.0;

/// Which dictionary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swing {
    Open,
    Close,
}

/// `Dictionary<BasePlayer, TimeSince>`, each value as the `Time.time` it counts from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Announced {
    opens: Vec<(Entity, f32)>,
    closes: Vec<(Entity, f32)>,
}

impl Announced {
    fn of(&mut self, swing: Swing) -> &mut Vec<(Entity, f32)> {
        match swing {
            Swing::Open => &mut self.opens,
            Swing::Close => &mut self.closes,
        }
    }
}

fn now(world: &World) -> f32 {
    world.resource::<crate::sim::SimTime>().seconds()
}

/// `false` when the call is neither announcement.
pub fn on_rpc(world: &mut World, player: Entity, door: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let run = match msg.name_id {
        RPC_NOTIFY_OPEN => notify_open,
        RPC_NOTIFY_CLOSE => notify_close,
        _ => return Ok(false),
    };
    let Some(decl) = dispatch::decl_for(world, door, msg.name_id) else { return Ok(false) };
    if dispatch::conditions(world, player, door, decl, msg)? {
        run(world, player, door);
    }
    Ok(true)
}

/// port: Door.Server_NotifyWoundedOpen
#[crate::probe::hit]
pub fn notify_open(world: &mut World, player: Entity, door: Entity) {
    notify(world, player, door, Swing::Open, OPEN_TIMEOUT);
}

/// port: Door.Server_NotifyWoundedClose
#[crate::probe::hit]
pub fn notify_close(world: &mut World, player: Entity, door: Entity) {
    notify(world, player, door, Swing::Close, CLOSE_TIMEOUT);
}

fn notify(world: &mut World, player: Entity, door: Entity, swing: Swing, timeout: &'static str) {
    if !crate::combat::wounded::is_wounded(world, player) {
        return;
    }
    let now = now(world);
    let Some(mut s) = world.get_mut::<DoorState>(door) else { return };
    let list = s.wounded.of(swing);
    match list.iter_mut().find(|(p, _)| *p == player) {
        Some((_, at)) => *at = now,
        None => list.push((player, now)),
    }
    invoke_closure(world, door, timeout, TIMEOUT);
}

/// port: Door.CheckTimedOutPlayers
#[crate::probe::hit]
fn check_timed_out_players(world: &mut World, door: Entity, swing: Swing) {
    let now = now(world);
    if let Some(mut s) = world.get_mut::<DoorState>(door) {
        s.wounded.of(swing).retain(|(_, at)| now - at <= TIMEOUT);
    }
}

/// Lockstep's timeout invokes; `false` when `method` is neither.
pub fn run_method(world: &mut World, door: Entity, method: &str) -> bool {
    let swing = match method {
        OPEN_TIMEOUT => Swing::Open,
        CLOSE_TIMEOUT => Swing::Close,
        _ => return false,
    };
    check_timed_out_players(world, door, swing);
    true
}

/// Whether a wounded `player` may open or close now; takes the announcement when so.
pub fn take(world: &mut World, player: Entity, door: Entity, swing: Swing) -> bool {
    if !world.contains_resource::<InvokeHandler>() {
        check_timed_out_players(world, door, swing);
    }
    let now = now(world);
    let Some(mut s) = world.get_mut::<DoorState>(door) else { return false };
    let list = s.wounded.of(swing);
    let Some(i) = list.iter().position(|&(p, at)| p == player && now - at > 2.5) else { return false };
    list.remove(i);
    true
}
