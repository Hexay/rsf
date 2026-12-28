//! `BaseFishingRod`: the cast, the wait for a bite and the ways a line is lost.
//! Its state sits in `NetIndex`'s caches, as `weapons::metal_detector`'s.

pub mod bobber;
mod catch;
mod fight;
mod land;
mod lookup;
pub mod overfished;
mod position;

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_physics::{Vec3, v3};
use rustc_hash::FxHashMap;

use crate::base::flags::{BUSY, RESERVED1, RESERVED6, RESERVED7, RESERVED8};
use crate::combat::player::body_forward;
use crate::deployable::ctx::{Args, flags, net_id, now, rpc_group, set, set_local, update};
use crate::entity::bounds::{position, world_frame};
use crate::entity::held::{owner_item_lose_condition, owner_player};
use crate::entity::held_port::get_item;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep::{cancel as cancel_invoke, invoke_repeating};
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetIndex, Networkable};
use crate::item::take::use_item;
use crate::math::unity::{add_v, scale_v};

pub use bobber::process_initial_cast;
pub use catch::{catch_process, run_queue};
pub use lookup::{fish_order, seed_order, set_allowed_items};
use lookup::Lure;

pub const CATCH_PROCESS: &str = "BaseFishingRod.CatchProcess";
pub const RESET_LINE: &str = "BaseFishingRod.ResetLine";
pub const PROCESS_INITIAL_CAST: &str = "FishingBobber.ProcessInitialCast";

const UP: Vec3 = v3(0.0, 1.0, 0.0);
/// fishing_rod.entity's fields.
const CONDITION_LOSS_ON_SUCCESS: f32 = 1.0;
const CONDITION_LOSS_ON_FAIL: f32 = 2.0;
const FISH_CATCH_DISTANCE: f32 = 1.0;
const MAX_CAST_DISTANCE: f32 = 10.0;

/// `FailReason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum FailReason {
    UserRequested = 0,
    BadAngle = 1,
    TensionBreak = 2,
    Unequipped = 3,
    TimeOut = 4,
    Success = 5,
    NoWaterFound = 6,
    Obstructed = 7,
    NoLure = 8,
    TooShallow = 9,
    TooClose = 10,
    TooFarAway = 11,
    PlayerMoved = 12,
}

/// `CatchState`; Aiming is the client's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum CatchState {
    #[default]
    None,
    Waiting,
    Catching,
    Caught,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Rod {
    state: CatchState,
    /// `Time.time` the bite comes.
    catch_time: f32,
    last_sight_check: f32,
    player_start: Vec3,
    /// `currentBobber.uid`.
    bobber: u64,
    /// `lastFish`, `fishableModifier` and `currentFishTarget`: the next cast never picks it.
    last_fish: Option<i32>,
    in_queue: bool,
    /// `currentFishState` (`fight::fish_state`); outlives its line.
    fish_state: i32,
    /// `nextFishStateChange`, `fishCatchDuration` and `lastStrainUpdate` as `Time.time`.
    next_change: f32,
    hooked_at: f32,
    strain_sent: f32,
    strain: f32,
}

/// `BaseFishingRod`, `FishingBobber` and `FishLookup` state.
#[derive(Debug, Default)]
pub(crate) struct Fishing {
    rods: FxHashMap<Entity, Rod>,
    casts: FxHashMap<Entity, bobber::Cast>,
    /// `updateFishingRodQueue`
    queue: Vec<Entity>,
    /// `FishLookup.AvailableFish`
    available: Option<Vec<i32>>,
    /// `BaseFishingRod.FishedSpots`: a cell's catches and the last one's `Time.time`.
    spots: FxHashMap<(i32, i32), (i32, f32)>,
}

fn fishing_mut(world: &mut World) -> &mut Fishing {
    &mut world.resource_mut::<NetIndex>().into_inner().1.fishing
}

fn rod_mut(world: &mut World, rod: Entity) -> &mut Rod {
    fishing_mut(world).rods.entry(rod).or_default()
}

fn rod_of(world: &World, rod: Entity) -> Option<&Rod> {
    world.resource::<NetIndex>().1.fishing.rods.get(&rod)
}

/// `currentBobber.uid`, 0 for none.
pub fn bobber_uid(world: &World, rod: Entity) -> u64 {
    rod_of(world, rod).map_or(0, |r| r.bobber)
}

/// `currentBobber.Get(serverside: true)`
fn current_bobber(world: &World, rod: Entity) -> Option<Entity> {
    crate::building::vis::entity_of(world, bobber_uid(world, rod))
}

/// port: BaseFishingRod.Server_RequestCast
#[crate::probe::hit]
pub fn request_cast(world: &mut World, player: Entity, rod: Entity, args: &[u8]) -> Result<(), RpcError> {
    let p = NetReader::new(args).vector3().map_err(|_| RpcError::InHandler("Server_RequestCast"))?;
    let Some(lure) = current_lure(world, rod) else {
        failed_cast(world, rod, FailReason::NoLure);
        return Ok(());
    };
    match position::evaluate(world, v3(p.x, p.y, p.z), player) {
        Ok((pos, body)) => cast(world, player, rod, lure, pos, body),
        Err(reason) => failed_cast(world, rod, reason),
    }
    Ok(())
}

fn cast(world: &mut World, player: Entity, rod: Entity, lure: Lure, pos: Vec3, body: position::Body) {
    let forward = body_forward(world, player);
    // TODO(exact): the rod's bone-posed `transform.position`.
    let from = add_v(add_v(world_frame(world, rod).0, scale_v(UP, 2.8)), scale_v(forward, 1.8));
    let Some(bob) = bobber::spawn(world, player, from, forward, pos) else { return };
    let ignore = rod_of(world, rod).and_then(|r| r.last_fish);
    let bite = lookup::get_fish(world, from, body, lure, ignore);
    if bite.overfished {
        overfished::warn(world, player);
    }
    use_lure(world, player, lure.uid, bite.used_lure);
    let uid = net_id(world, bob);
    let r = rod_mut(world, rod);
    r.last_fish = bite.fish;
    r.bobber = uid;
    rpc_group(world, rod, "Client_ReceiveCastPoint", Args::new().u64(uid));
    crate::entity::rpc::signal_broadcast_no_arg(world, player, crate::guns::broadcast::SIGNAL_ATTACK, 0);
    let wait = catch::bite_delay(world, lure.itemid, bite.fish);
    let at = now(world) + wait;
    let start = position(world, player).unwrap_or_default();
    let r = rod_mut(world, rod);
    r.catch_time = at;
    r.player_start = start;
    set(world, rod, BUSY, true);
    rod_mut(world, rod).state = CatchState::Waiting;
    invoke_repeating(world, rod, Invoke::CatchProcess, 0.0, 0.0);
    rod_mut(world, rod).in_queue = false;
}

/// port: BaseFishingRod.GetCurrentLure
#[crate::probe::hit]
fn current_lure(world: &World, rod: Entity) -> Option<Lure> {
    let i = get_item(world, rod)?.contents.as_ref()?.items.iter().find(|i| i.position == 0)?;
    Some(Lure { uid: i.uid, itemid: i.itemid, amount: i.amount })
}

fn use_lure(world: &mut World, player: Entity, uid: u64, n: i32) {
    let Some(mut inv) = world.get_mut::<crate::entity::inventory::PlayerInventory>(player) else { return };
    let Some(root) = inv.containers.0.iter().position(|c| crate::loot::nested::holds(c, uid)) else { return };
    let Some(item) = crate::loot::nested::item_mut(&mut inv.containers, uid) else { return };
    if use_item(item, n) {
        crate::item::removes::remove_player_item(world, player, uid);
        return;
    }
    let top = &mut inv.containers.0[root];
    top.dirty = true;
    if let Some(holder) = crate::loot::nested::holder_mut(top, uid) {
        holder.dirty = true;
    }
}

/// port: BaseFishingRod.FailedCast
#[crate::probe::hit]
fn failed_cast(world: &mut World, rod: Entity, reason: FailReason) {
    rod_mut(world, rod).state = CatchState::None;
    rpc_group(world, rod, "Client_ResetLine", Args::new().i32(reason as i32));
}

/// port: BaseFishingRod.Server_Cancel(RPCMessage)
#[crate::probe::hit]
pub fn cancel(world: &mut World, _: Entity, rod: Entity, _: &[u8]) -> Result<(), RpcError> {
    if !rod_of(world, rod).is_some_and(|r| r.state == CatchState::Caught) {
        reset_line(world, rod, FailReason::UserRequested);
    }
    Ok(())
}

/// port: BaseFishingRod.ResetLine — 6 s after a catch, whatever the rod does by then.
#[crate::probe::hit]
pub fn reset_landed(world: &mut World, rod: Entity) {
    reset_line(world, rod, FailReason::Success);
}

/// port: BaseFishingRod.Server_Cancel(FailReason)
#[crate::probe::hit]
fn reset_line(world: &mut World, rod: Entity, reason: FailReason) {
    let old_flags = flags(world, rod);
    let wear = if reason == FailReason::Success { CONDITION_LOSS_ON_SUCCESS } else { CONDITION_LOSS_ON_FAIL };
    owner_item_lose_condition(world, rod, wear);
    // the wear can break the rod, which kills it
    let alive = world.get::<Networkable>(rod).is_some();
    if alive {
        set_local(world, rod, BUSY | RESERVED6 | RESERVED7 | RESERVED8 | RESERVED1, false);
        cancel_invoke(world, rod, Invoke::CatchProcess);
    }
    rod_mut(world, rod).state = CatchState::None;
    if let Some(b) = current_bobber(world, rod) {
        bobber::kill(world, b);
        rod_mut(world, rod).bobber = 0;
    }
    if alive {
        rpc_group(world, rod, "Client_ResetLine", Args::new().i32(reason as i32));
        if flags(world, rod) != old_flags {
            update(world, rod);
        }
    } else {
        fishing_mut(world).rods.remove(&rod);
    }
}

/// port: BaseFishingRod.OnHeldChanged — after the base's.
#[crate::probe::hit]
pub fn on_held_changed(world: &mut World, rod: Entity) {
    if rod_of(world, rod).is_some_and(|r| r.state != CatchState::None) {
        reset_line(world, rod, FailReason::Unequipped);
    }
}

fn owner(world: &World, rod: Entity) -> Option<Entity> {
    owner_player(world, rod)
}
