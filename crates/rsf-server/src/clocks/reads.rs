//! Vanilla's `Time.realtimeSinceStartup` reads, call by call (`rsf.pins` `clock_ticks` `real_read`,
//! tools/tap RealReadTap): the clock moves inside a frame, ours holds still. Without a record (live
//! play, older captures) every read is `sim::realtime`.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use super::due::Now;
use super::pins::Tick;
use crate::gather::pins::SpawnPins;

pub const TEAM_CREATE: &str = "RelationshipManager.CreateTeam";
pub const TEAM_SEND: &str = "BasePlayer.TeamUpdate";
/// A live team's `teamStartTime` at a mark, keyed by team id.
pub const TEAM_START: &str = "PlayerTeam.teamStartTime";
pub const BAG_TIMER: &str = "SleepingBag.SetBagTimer";
pub const BAG_UNLOCK: &str = "SleepingBag.GetUnlockSeconds";
/// The one wall clock read: its record holds the `uint` itself, not float bits.
pub const LIFE_START: &str = "BasePlayer.LifeStoryStart";

/// Wall clock milliseconds: the record holds the high and the low half.
pub const CLAN_STAMP: &str = "ClanUtility.Timestamp";
const WORLD_DECAY: &str = "ServerBuildingManager.WorldDecayTick";
const BUILDING_DECAY: &str = "ServerBuildingManager.BuildingDecayTick";

/// One tick's `realtimeSinceStartup - lastFlameTick`: the record holds the difference, not the reads (tools/replay `flame_ticks.rs`).
pub const FLAME_TICK: &str = "FlameThrower.FlameTick";

/// One `ServerDo` that turned an NPC sentry's gun: its dt, then vanilla's state for diagnosis (tools/tap SentryAimTap).
pub const SENTRY_AIM: &str = "AutoTurret.UpdateAiming";

/// How far a recorded call may be from ours, in `Time.time` seconds, and still be it.
pub const CALL_REACH: f32 = 1.0;

/// One call's reads, in order.
pub struct Reads {
    recorded: std::vec::IntoIter<f32>,
    last: f32,
}

impl Reads {
    /// The next read; past the recorded ones, the last again.
    pub fn read(&mut self) -> f32 {
        self.last = self.recorded.next().unwrap_or(self.last);
        self.last
    }
}

/// Takes `site`'s next recorded call for `key` (the player's SteamID; 0 = the site has none).
pub fn call(world: &mut World, site: &str, key: u64) -> Reads {
    let recorded: Vec<f32> = take(world, site, key).unwrap_or_default().into_iter().map(f32::from_bits).collect();
    Reads { recorded: recorded.into_iter(), last: crate::sim::realtime(world) }
}

/// `Epoch.Current` as LifeStoryStart read it for the player: whole seconds, milliseconds into its frame.
// TODO(exact): a capture without the record takes the frame's own second (real-clocks-v1: the join ran over a second's edge)
pub fn life_start(world: &mut World, user: u64) -> u32 {
    let read = take(world, LIFE_START, user).and_then(|r| r.first().copied());
    read.unwrap_or_else(|| crate::persist::epoch_now(world))
}

/// The step of a player's next recorded `FlameTick`.
pub fn flame_step(world: &mut World) -> Option<f32> {
    take(world, FLAME_TICK, 0)?.first().copied().map(f32::from_bits)
}

/// Every recorded `ClanUtility.Timestamp` in read order, (`Time.time`, Unix ms); `None` without one.
pub fn clan_stamps(world: &World) -> Option<VecDeque<(f32, i64)>> {
    let q = world.get_resource::<SpawnPins>()?.clocks.real_read.get("0")?;
    let ms = |rts: &[u32]| Some(i64::from(*rts.first()?) << 32 | i64::from(*rts.get(1)?));
    let all: VecDeque<_> = q
        .iter()
        .filter(|t| t.state.as_deref() == Some(CLAN_STAMP))
        .filter_map(|t| Some((f32::from_bits(t.tt?), ms(&t.rts)?)))
        .collect();
    (!all.is_empty()).then_some(all)
}

/// `ServerBuildingManager`'s decay cursors and lists at the first mark (tools/tap DecayOrderTap): the world record, then
/// the building one, after the mark's `Time.time`; `None` without them.
pub fn decay_order(world: &World) -> Option<(f32, Vec<u32>, Vec<u32>)> {
    let q = world.get_resource::<SpawnPins>()?.clocks.real_read.get("0")?;
    let first = |state: &str| q.iter().find(|t| t.state.as_deref() == Some(state));
    let loose = first(WORLD_DECAY)?;
    Some((loose.at(), loose.rts.to_vec(), first(BUILDING_DECAY)?.rts.to_vec()))
}

fn is_aim_step(t: &Tick) -> bool {
    t.state.as_deref() == Some(SENTRY_AIM)
}

pub fn has_aim_steps(q: &VecDeque<Tick>) -> bool {
    q.iter().any(is_aim_step)
}

/// Takes a sentry's recorded aim steps up to `now`; those before the loaded save are dropped.
pub fn aim_steps(q: &mut VecDeque<Tick>, now: Now) -> Vec<Vec<f32>> {
    let mut steps = Vec::new();
    q.retain(|t| {
        let due = is_aim_step(t) && t.at() <= now.game;
        if due && t.at() > now.loaded {
            steps.push(t.rts.iter().copied().map(f32::from_bits).collect());
        }
        !due
    });
    steps
}

fn take(world: &mut World, site: &str, key: u64) -> Option<Vec<u32>> {
    let now = crate::determinism::start::time(world);
    let mut pins = world.get_resource_mut::<SpawnPins>()?;
    let q = pins.clocks.real_read.get_mut(&key.to_string())?;
    let near = |tt: Option<u32>| tt.is_some_and(|b| (f32::from_bits(b) - now).abs() <= CALL_REACH);
    let i = q.iter().position(|t| t.state.as_deref() == Some(site) && near(t.tt))?;
    Some(q.remove(i)?.rts.clone())
}

/// A loaded team's `teamStartTime` (unsaved), as a mark found it.
pub fn team_start(world: &World, team: u64) -> Option<f32> {
    let q = world.get_resource::<SpawnPins>()?.clocks.real_read.get(&team.to_string())?;
    q.iter().find(|t| t.state.as_deref() == Some(TEAM_START))?.rt()
}
