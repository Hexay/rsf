use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::BasePlayer;
use rsf_server::combat::state::CombatState;
use rsf_server::determinism::start::{self, StartFrame};
use rsf_server::entity::player_lookup::{can_suicide, mark_suicide};
use rsf_server::entity::save::SaveInfo;
use rsf_server::persist::player_disk::LoadedTimers;
use rsf_server::sim::{self, RealTimeSkew, SimTime};
use rsf_server::vehicle::catapult::since_last_fire;

const DT: f64 = 0.03125;

/// Lockstep 40 frames past its start frame, `SimTime` far from 0 (coarse f32 seconds), realtime
/// 3600 s ahead of `Time.time` as the tap's DetClock.
fn lockstep() -> World {
    let mut w = World::new();
    w.insert_resource(SimTime { now: Duration::from_secs_f64(1_000_000.1), frame: 50, delta: DT as f32 });
    w.insert_resource(StartFrame { frame: 10, dt: DT });
    w.insert_resource(RealTimeSkew(3600.0));
    w
}

fn advance(w: &mut World, frames: u64) {
    let mut t = w.resource_mut::<SimTime>();
    t.now += Duration::from_secs_f64(frames as f64 * DT);
    t.frame += frames;
}

/// `nextSuicideTime` is `realtimeSinceStartup + 60`, as a vector reads it.
#[test]
fn suicide_stamp_is_realtime() {
    let mut w = lockstep();
    let e = w.spawn_empty().id();
    mark_suicide(&mut w, e);
    assert_eq!(w.get::<CombatState>(e).unwrap().next_suicide, sim::realtime(&w) + 60.0);
    assert!(!can_suicide(&w, e));
}

/// `timeSinceLastFire` (a `TimeSince`, 0 until the first shot) is `Time.time` since the start frame.
#[test]
fn catapult_never_fired_counts_from_time_zero() {
    let mut w = lockstep();
    let e = w.spawn_empty().id();
    assert_eq!(since_last_fire(&w, e), start::time(&w));
    assert_eq!(start::time(&w), 1.25);
}

/// A loaded player's `mortarCooldown` (`TimeUntil`) and `loadingTimeout` (`RealTimeUntil`) save
/// what is left of them on vanilla's clocks.
#[test]
fn loaded_timers_count_down_on_vanilla_clocks() {
    let mut w = lockstep();
    let bp = BasePlayer { mortar_cooldown: 30.3, loading_timeout: 200.7, ..Default::default() };
    let timers = LoadedTimers::of(&w, &bp);
    let (t0, r0) = (start::time(&w), sim::realtime(&w));
    advance(&mut w, 7);
    let (t1, r1) = (start::time(&w), sim::realtime(&w));
    let t = *w.resource::<SimTime>();
    let mut out = BasePlayer::default();
    timers.save(&w, (1, 2), SaveInfo::disk(t.seconds(), t.frame), &mut out);
    assert_eq!(out.mortar_cooldown, (t0 + 30.3) - t1);
    assert_eq!(out.loading_timeout, (r0 + 200.7) - r1);
}
