//! Vanilla's `Time.realtimeSinceStartup` reads, call by call (`rsf.pins` `clock_ticks` `real_read`,
//! tools/tap RealReadTap): the clock moves inside a frame, ours holds still. Without a record (live
//! play, older captures) every read is `sim::realtime`.

use bevy_ecs::prelude::*;

use crate::gather::pins::SpawnPins;

pub const TEAM_CREATE: &str = "RelationshipManager.CreateTeam";
pub const TEAM_SEND: &str = "BasePlayer.TeamUpdate";
/// A live team's `teamStartTime` at a mark, keyed by team id.
pub const TEAM_START: &str = "PlayerTeam.teamStartTime";
pub const BAG_TIMER: &str = "SleepingBag.SetBagTimer";
pub const BAG_UNLOCK: &str = "SleepingBag.GetUnlockSeconds";

/// How far a recorded call may be from ours, in `Time.time` seconds, and still be it.
const CALL_REACH: f32 = 1.0;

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
    let recorded = take(world, site, key).unwrap_or_default();
    Reads { recorded: recorded.into_iter(), last: crate::sim::realtime(world) }
}

fn take(world: &mut World, site: &str, key: u64) -> Option<Vec<f32>> {
    let now = crate::determinism::start::time(world);
    let mut pins = world.get_resource_mut::<SpawnPins>()?;
    let q = pins.clocks.real_read.get_mut(&key.to_string())?;
    let near = |tt: Option<u32>| tt.is_some_and(|b| (f32::from_bits(b) - now).abs() <= CALL_REACH);
    let i = q.iter().position(|t| t.state.as_deref() == Some(site) && near(t.tt))?;
    Some(q.remove(i)?.rts.iter().map(|&b| f32::from_bits(b)).collect())
}

/// A loaded team's `teamStartTime` (unsaved), as a mark found it.
pub fn team_start(world: &World, team: u64) -> Option<f32> {
    let q = world.get_resource::<SpawnPins>()?.clocks.real_read.get(&team.to_string())?;
    q.iter().find(|t| t.state.as_deref() == Some(TEAM_START))?.rt()
}
