use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::BasePlayer;
use rsf_server::combat::state::CombatState;
use rsf_server::determinism::start::{self, StartFrame};
use rsf_server::entity::player_lookup::{can_suicide, mark_suicide};
use rsf_server::entity::attack::{AttackCooldown, calculate_cooldown_time, has_attack_cooldown, start_attack_cooldown};
use rsf_server::entity::networkable_port::get_network_time;
use rsf_server::entity::save::SaveInfo;
use rsf_server::persist::player_disk::LoadedTimers;
use rsf_server::sim::{self, RealTimeSkew, SimTime};
use rsf_server::teams::update::anchored_start;
use rsf_server::vehicle::catapult::since_last_fire;

const DT: f64 = 0.03125;

/// Lockstep 40 frames past its start frame, `SimTime` far from 0 (coarse f32 seconds), realtime
/// 3600 s ahead of `Time.time` as the tap's DetClock.
fn lockstep() -> World {
    let mut w = World::new();
    w.insert_resource(SimTime { now: Duration::from_secs_f64(1_000_000.1), frame: 50, delta: DT as f32, ..Default::default() });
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

/// The IO graph's `Time.time` stands at 0 from the load through the start frame: a stamp of the
/// load (a water catcher's `nextCollect`) is due in vanilla's frame.
#[test]
fn io_clock_starts_with_the_start_frame() {
    let mut w = World::new();
    w.insert_resource(SimTime { delta: DT as f32, ..Default::default() });
    let clock = |w: &mut World| rsf_server::io::with_io_world(w, false, |io, _| (io.clock.time, io.clock.delta)).0;
    assert_eq!(clock(&mut w), 0.0);
    w.insert_resource(StartFrame { frame: 1, dt: DT });
    advance(&mut w, 1);
    assert_eq!(rsf_server::io::with_io_world(&mut w, false, |io, _| (io.clock.time, io.clock.delta)), (0.0, 0.0));
    advance(&mut w, 1);
    assert_eq!(clock(&mut w), DT as f32);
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

/// DetClock's wall clocks (`OffsetUtcNow` = `Epoch.Current`, 2026-01-01Z + 3600 + f/32) and
/// `FrameCount` (2^24 + f) at vanilla det frame f.
#[test]
fn lockstep_epoch_and_frame_count_are_detclock() {
    let mut w = lockstep();
    let mut cfg = rsf_server::ServerConfig::from_args(["+rsf.map", "m.map"].map(String::from)).unwrap();
    cfg.determ.lockstep = DT;
    cfg.clock.time = 123.5;
    rsf_server::determinism::lockstep_defaults(&mut cfg).unwrap();
    rsf_server::persist::init(&mut w, &cfg, None);
    for f in [40_u64, 41, 71, 72, 1000] {
        w.resource_mut::<SimTime>().frame = 10 + f;
        assert_eq!(rsf_server::persist::epoch_now(&w), 1_767_225_600 + 3600 + (f as f64 * DT) as u32, "f {f}");
        assert_eq!(start::frame_count(&w), (1 << 24) + f);
    }
}

/// `GetNetworkTime` (snapshot `baseEntity.time`, train/crane times) is `Time.time`.
#[test]
fn network_time_is_time_time() {
    let mut w = lockstep();
    let e = w.spawn_empty().id();
    assert_eq!(get_network_time(&w, e), (40.0 * DT) as f32);
}

/// `nextAttackTime` runs on `Time.time` for every owner (was the sim clock off NPC brains).
#[test]
fn attack_cooldown_is_time_time() {
    let mut w = lockstep();
    let weapon = w.spawn_empty().id();
    start_attack_cooldown(&mut w, weapon, None, 1.0);
    let now = (40.0 * DT) as f32;
    let want = calculate_cooldown_time(f32::NEG_INFINITY, 1.0, now, 0.1, DT as f32);
    assert_eq!(w.get::<AttackCooldown>(weapon).unwrap().next_attack_time, want);
    assert!(has_attack_cooldown(&w, weapon));
}

/// The frame a cooldown forgives is `max(deltaTime, smoothDeltaTime)`: a short frame among long
/// ones still forgives the smoothed one (was its own delta).
#[test]
fn a_short_frame_forgives_the_smoothed_delta() {
    let mut w = lockstep();
    let (weapon, short) = (w.spawn_empty().id(), 0.005);
    let mut t = w.resource_mut::<SimTime>();
    t.set_delta(0.1);
    t.set_delta(short);
    let smooth = t.smooth_delta();
    assert!(smooth > 0.04, "{smooth}");
    start_attack_cooldown(&mut w, weapon, None, 1.0);
    let now = (40.0 * DT) as f32;
    let want = calculate_cooldown_time(f32::NEG_INFINITY, 1.0, now, 0.1, smooth);
    assert_eq!(w.get::<AttackCooldown>(weapon).unwrap().next_attack_time, want);
    assert!(want < calculate_cooldown_time(f32::NEG_INFINITY, 1.0, now, 0.1, short));
}

/// A save-loaded team (`teamStartTime` unsaved) reports vanilla's first `teamLifetime` on the send
/// pinned to it, and counts on from there (regress world-paint's numbers).
#[test]
fn loaded_team_lifetime_anchors_on_vanilla_first_send() {
    let ulp = 1.0 / 8192.0;
    let (now, lifetime) = (1812.1013_f32, 1394.8545_f64);
    let start = anchored_start(now, 10.0, 10.002, lifetime);
    assert!(((now - start) as f64 - lifetime).abs() <= ulp);
    let start = anchored_start(now + 4.0, 14.0, 10.002, lifetime);
    assert!(((now + 4.0 - start) as f64 - (lifetime + 4.0)).abs() <= ulp);
}
