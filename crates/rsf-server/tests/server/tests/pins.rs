use std::time::Duration;

use bevy_ecs::prelude::*;

use crate::clocks::frames;
use crate::gather::pins::SpawnPins;
use crate::metabolism::tod::{self, STEP, TICKS_PER_DAY, TimeCurves, TodClock};
use crate::metabolism::tod_frame::hour_in_frame;
use crate::metabolism::tod_phase::{self, Phase};
use crate::persist::clocks::LoadedAt;
use crate::sim::SimTime;

/// `json` loaded through a pins file, as `+rsf.pins` does.
pub(super) fn load(json: &str) -> SpawnPins {
    // tests run in parallel threads of one process: one file per call
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("rsf-pins-{}-{n}.json", std::process::id()));
    std::fs::write(&path, json).unwrap();
    let pins = SpawnPins::load(&path).unwrap();
    _ = std::fs::remove_file(&path);
    pins
}

#[test]
fn several_players_spawn_and_tick_on_their_own_pins() {
    let mut p = load(
        r#"{"spawns":{"11":[[1,2,3,90],[4,5,6,0]]},"inventory_ticks":[1.0],
            "inventory_ticks_by_user":{"11":[2.0]},"hold_clock":true,
            "inventory_periods_by_user":{"11":[[2.0,0.1007],[60.0,0.0991]]}}"#,
    );
    assert!(p.pins_world(), "a held clock pins the world");
    assert_eq!(p.spawn_of(11), Some([1.0, 2.0, 3.0, 90.0]));
    p.spawned(11);
    assert_eq!(p.spawn_of(11), Some([4.0, 5.0, 6.0, 0.0]));
    assert_eq!(p.spawn_of(12), None);
    let inv = &p.inventory;
    assert_eq!((inv.ticks_of(11), inv.ticks_of(12)), (&[2.0][..], &[1.0][..]));
}

#[test]
fn recorded_inventory_runs_pin_the_next_run() {
    let [a, b] = [10.05f32, 10.151].map(f32::to_bits);
    let p = load(&format!(r#"{{"clock_ticks":{{"inventory":{{"11":[{{"tt":{a}}},{{"tt":{b}}}]}}}}}}"#));
    let c = &p.clocks;
    let runs = [9.0, 10.05, 10.1, 10.151].map(|now| c.next_inventory_run(11, None, now).map(|r| r.map(|t| t.at())));
    assert_eq!(runs, [Some(10.05), Some(10.151), Some(10.151), None].map(Some), "none past the last");
    assert!(c.next_inventory_run(12, None, 0.0).is_none(), "no records of this player");
}

/// proj2-anchortie #87: the packet is stamped 0.16 ms into the frame whose invokes run after it.
#[test]
fn a_recorded_run_comes_after_its_frames_packet_and_beat() {
    let frame = 87.086f64;
    let p = load(&format!(
        r#"{{"clock_ticks":{{"frame_origin":100.0,"frame_lag":0.001,"inventory":{{"11":[{{"tt":{0}}},{{"tt":{0},"after":{1}}}]}}}}}}"#,
        ((100.0 + frame) as f32).to_bits(),
        frame + 0.00016,
    ));
    let runs = &p.clocks.inventory["11"];
    // Sim clock = pins' clock + 5 s; packets and the beat arrive 1 ms late.
    let due = |i: usize| f64::from(p.clocks.run_due(&runs[i], 5.0 - 100.0, true)) - 5.0;
    assert!((due(0) - frame - 0.001).abs() < 2e-5, "{}", due(0));
    assert!((due(1) - frame - 0.00116).abs() < 2e-5, "{}", due(1));
}

/// combat6-bites-s25 #138: vanilla's frame began at 1.4979 s, its update went out at 1.5021 s.
#[test]
fn off_the_grid_a_recorded_run_comes_when_vanilla_ran_it() {
    let frame = 87.086f64;
    let p = load(&format!(
        r#"{{"clock_ticks":{{"frame_origin":100.0,"frame_lag":0.001,"inventory":{{"11":[{{"tt":{},"after":{},"ran":{}}}]}}}}}}"#,
        ((100.0 + frame) as f32).to_bits(),
        frame + 0.00016,
        frame + 0.0041,
    ));
    let due = |grid| f64::from(p.clocks.run_due(&p.clocks.inventory["11"][0], 5.0 - 100.0, grid)) - 5.0 - frame;
    assert!((due(false) - 0.0051).abs() < 2e-5, "{}", due(false));
    assert!((due(true) - 0.00116).abs() < 2e-5, "a grid step is a frame's start: {}", due(true));
}

/// io-fuelgen-s10 #21: the run of frame 10.5896 went out at 10.6561 + the packet delay, the next one's frame began at 10.6568.
#[test]
fn a_run_taken_late_in_its_frame_does_not_skip_the_next() {
    let p = load(&format!(
        r#"{{"clock_ticks":{{"inventory":{{"11":[{{"tt":{}}},{{"tt":{}}},{{"tt":{}}}]}}}}}}"#,
        10.5896f32.to_bits(), 10.6568f32.to_bits(), 10.7628f32.to_bits()
    ));
    let next = |taken, now| p.clocks.next_inventory_run(11, taken, now).unwrap().map(|r| r.at());
    assert_eq!(next(Some(10.5896), 10.6571), Some(10.6568));
    assert_eq!(next(None, 10.6571), Some(10.7628));
    assert_eq!(next(Some(10.7628), 10.7), None);
}

fn tod_world(fraction: f32, now: f32, delta: f32) -> World {
    let mut world = World::new();
    let mut c = TodClock::load(738_000 * TICKS_PER_DAY + TICKS_PER_DAY / 2, TimeCurves::new(&std::array::from_fn(|h| h as f32)), 80.0);
    c.fraction = fraction;
    world.insert_resource(c);
    world.insert_resource(SimTime { now: Duration::from_secs_f32(now), delta, ..Default::default() });
    world
}

/// The clock's hour after `dts`.
fn hour_after(world: &World, dts: &[f32]) -> Option<f32> {
    let mut c = world.resource::<TodClock>().clone();
    dts.iter().for_each(|&dt| _ = c.frame(dt, 80.0));
    Some(c.cycle.hour)
}

/// metab-respawn-s30: the run's step comes before any other of its frame, so the frame before is not handed out yet.
#[test]
fn a_recorded_run_reads_the_hour_of_its_own_frame() {
    let mut world = tod_world(0.0, 10.0, 0.004);
    let (at, dt) = (10.0f32.to_bits(), 0.034f32);
    world.insert_resource(load(&format!(
        r#"{{"clock_ticks":{{"frame_lag":0.001,"frames":[{0},{0},{0},{0}],"frame_runs":[[0,{at}]],"save_rt":{{"1":[{{"tt":{at},"fi":0}}]}}}}}}"#,
        dt.to_bits()
    )));
    world.insert_resource(LoadedAt { time: 10.0, ..Default::default() });
    assert_eq!(frames::take_due(&mut world), Some(vec![]));
    assert_eq!(hour_in_frame(&world, 10.0), hour_after(&world, &[dt]));
    assert_eq!(hour_in_frame(&world, 10.034), hour_after(&world, &[dt; 2]));
    assert_ne!(hour_after(&world, &[dt]), hour_after(&world, &[dt; 2]));
}

/// RespawnAt reads `Epoch.Current` milliseconds after its frame began: the recorded read decides the second.
#[test]
fn a_replayed_life_is_born_at_its_recorded_second() {
    let mut h = super::harness::Harness::new();
    let tt = 0f32.to_bits();
    h.sim.world_mut().insert_resource(load(&format!(
        r#"{{"clock_ticks":{{"real_read":{{"7":[{{"tt":{tt},"state":"BasePlayer.LifeStoryStart","rts":[1798429374]}}]}}}}}}"#
    )));
    h.join(1, 7);
    let e = crate::admin::active_players(h.sim.world())[0];
    let p = h.sim.world().get::<crate::entity::player::Player>(e).unwrap();
    assert_eq!(p.life_story.as_ref().unwrap().time_born, 1_798_429_374);
}

#[test]
fn without_recorded_frames_a_run_reads_the_hour_at_its_frames_time() {
    let world = tod_world(STEP - 0.003, 10.004, 0.0042);
    assert_eq!(hour_in_frame(&world, 10.003), hour_after(&world, &[0.0032]), "the step's part up to the frame");
    assert_ne!(hour_in_frame(&world, 10.003), tod::hour(&world));
}

#[test]
fn pins_bare_list_is_spots_only() {
    let mut p = load(r#"[{"node":7,"pos":[1,2,3],"rot":[0,90,0]},{"node":7,"pos":[4,5,6],"rot":[0,0,0]}]"#);
    assert!(!p.pins_world());
    assert_eq!(p.take(7).map(|s| s.pos), Some([1.0, 2.0, 3.0]));
    assert_eq!(p.take(7).map(|s| s.pos), Some([4.0, 5.0, 6.0]));
    assert!(p.take(7).is_none());
}

/// alloweditems-bait-s10: a step of ours came between the frame's start and its run.
#[test]
fn a_run_reads_its_frames_hour_after_a_later_step_moved_the_clock() {
    let mut world = tod_world(STEP - 0.003, 10.004, 0.004);
    let before = tod::hour(&world);
    tod::update(&mut world);
    let moved = tod::hour(&world);
    assert_ne!(before, moved);
    world.insert_resource(SimTime { now: Duration::from_secs_f32(10.008), delta: 0.004, ..Default::default() });
    assert_eq!(hour_in_frame(&world, 10.002), before);
    assert_eq!(hour_in_frame(&world, 10.0035), moved);
}

#[test]
fn a_recorded_frame_already_handed_out_still_gives_its_own_hour() {
    let mut world = tod_world(0.0, 10.0, 0.004);
    let (at, dt) = (10.0f32.to_bits(), 0.034f32);
    world.insert_resource(load(&format!(
        r#"{{"clock_ticks":{{"frames":[{0},{0},{0},{0}],"frame_runs":[[0,{at}]],"save_rt":{{"1":[{{"tt":{at},"fi":0}}]}}}}}}"#,
        dt.to_bits()
    )));
    world.insert_resource(LoadedAt { time: 10.0, ..Default::default() });
    let own = hour_after(&world, &[dt]);
    world.insert_resource(SimTime { now: Duration::from_secs_f32(10.069), delta: 0.069, ..Default::default() });
    tod::update(&mut world);
    assert_ne!(tod::hour(&world), own);
    assert_eq!(hour_in_frame(&world, 10.0), own);
}

/// The `dateTime` a snapshot `e` seconds after the load reads, the clock loaded at `phase`.
fn sample(world: &World, phase: f64, e: f64) -> i64 {
    let mut c = world.resource::<TodClock>().clone();
    (0..((phase + e) / f64::from(STEP)) as u32).for_each(|_| _ = c.frame(STEP, 80.0));
    c.binary()
}

/// Two samples 1 ms inside either end of a step fix the phase to 2 ms; they went out 8 ms into their frames.
#[test]
fn a_frameless_phase_comes_from_the_snapshots_own_time() {
    let mut world = tod_world(0.0, 2.0, 0.004);
    let phase = 0.020;
    let es = [150.0 * f64::from(STEP) + 0.001 - phase, 300.0 * f64::from(STEP) - 0.001 - phase];
    let v = es.map(|e| sample(&world, phase, e));
    let t = es.map(|e| ((98.0 + e) as f32).to_bits());
    let pins = load(&format!(
        r#"{{"clock_ticks":{{"frame_origin":100.0,"tod_t":[[{},{}],[{},{}]],"engine_times":[[{},0],[{},0]]}}}}"#,
        es[0] - 2.0 + 0.008, v[0], es[1] - 2.0 + 0.008, v[1], t[0], t[1]
    ));
    world.insert_resource(pins);
    world.insert_resource(LoadedAt { time: 0.0, ..Default::default() });
    world.insert_resource(crate::animal::puppet::Puppets::default());
    crate::animal::puppet::start_clock(&mut world);
    let Phase::HeadStart(u, stalls) = tod_phase::pin(&world, world.resource::<TodClock>()) else { panic!("no head start") };
    assert!((u - phase).abs() < 1e-4 && stalls.is_empty(), "{u}");
}

/// Without `clock_ticks.tod`'s slack of two frames, and the middle of what the samples allow.
#[test]
fn a_recorded_frames_phase_comes_from_the_samples_own_frames() {
    let mut world = tod_world(0.0, 100.0, 0.01);
    let phase = 0.020;
    // (phase + k·0.01) / STEP is 0.9 and 0.1 past a whole step.
    let ks = [101, 205];
    let v = ks.map(|k| sample(&world, phase, f64::from(k) * 0.01));
    let tts: Vec<u32> = (1..=700).map(|k| ((100.0 + f64::from(k) * 0.01) as f32).to_bits()).collect();
    let pins = load(&format!(
        r#"{{"clock_ticks":{{"frame_origin":100.0,"frames":{:?},"frame_tts":{tts:?},"frame_runs":[[0,{}]],"save_rt":{{"1":[{{"tt":{},"fi":0}}]}},
            "tod_t":[[{},{}],[{},{}]],"engine_times":[[{},0],[{},0]]}}}}"#,
        vec![0.01f32.to_bits(); 700], tts[0], 100.0f32.to_bits(),
        f64::from(ks[0]) * 0.01, v[0], f64::from(ks[1]) * 0.01, v[1], tts[ks[0] as usize - 1], tts[ks[1] as usize - 1]
    ));
    world.insert_resource(pins);
    world.insert_resource(LoadedAt { time: 100.0, ..Default::default() });
    let Phase::Pinned(f) = tod_phase::pin(&world, world.resource::<TodClock>()) else { panic!("not pinned") };
    let at = |f: f64, k: i32| ((f + f64::from(k) * 0.01) / f64::from(STEP)) as u32;
    let (lo, hi) = (0..333).map(|i| f64::from(i) * 1e-4).filter(|&f| ks.iter().all(|&k| at(f, k) == at(phase, k))).fold((1.0f64, 0.0f64), |r, f| (r.0.min(f), r.1.max(f)));
    assert!((f64::from(f) - (lo + hi) / 2.0).abs() < 4e-4, "{f} in {lo}..{hi}");
}

/// antihack3-vineterrain-s32: the snapshot alone allows a whole step.
#[test]
fn a_frameless_phase_also_fits_the_end_save() {
    let mut world = tod_world(0.0, 2.0, 0.004);
    let phase = 0.020;
    // The end save is read 1 ms before a step's end: no phase over 21 ms.
    let (snap, end) = (150.0 * f64::from(STEP) - 0.016 - phase, 300.0 * f64::from(STEP) - 0.001 - phase);
    let bits = |e: f64| ((98.0 + e) as f32).to_bits();
    let pins = load(&format!(
        r#"{{"clock_ticks":{{"frame_origin":100.0,"tod_t":[[{},{}]],"engine_times":[[{},0]],"tod_end":[{},{}]}}}}"#,
        snap - 2.0, sample(&world, phase, snap), bits(snap), bits(end), sample(&world, phase, end)
    ));
    world.insert_resource(pins);
    world.insert_resource(LoadedAt { time: 0.0, ..Default::default() });
    world.insert_resource(crate::animal::puppet::Puppets::default());
    crate::animal::puppet::start_clock(&mut world);
    let Phase::HeadStart(u, _) = tod_phase::pin(&world, world.resource::<TodClock>()) else { panic!("no head start") };
    // The snapshot allows [2.7, 36) ms, the end save [-12.3, 21).
    assert!((u - (0.0026667 + 0.021) / 2.0).abs() < 2e-4, "{u}");
}

/// The phase pinned with a snapshot in frame 103 and the end save in frame 401, `n` frames recorded, and the phases the
/// samples of recorded frames allow.
fn end_save_phase(n: u32) -> (f64, f64, f64) {
    let mut world = tod_world(0.0, 100.0, 0.01);
    let phase = 0.020;
    // (phase + k·0.01) / STEP is 0.5 past a whole step for the snapshot, 0.9 for the end save.
    let (snap, end) = (103, 101 + 300);
    let at = |k: u32| ((100.0 + f64::from(k) * 0.01) as f32).to_bits();
    let tts: Vec<u32> = (1..=n).map(at).collect();
    let pins = load(&format!(
        r#"{{"clock_ticks":{{"frame_origin":100.0,"frames":{:?},"frame_tts":{tts:?},"frame_runs":[[0,{}]],
            "save_rt":{{"1":[{{"tt":{},"fi":0}},{{"tt":{},"fi":{}}}]}},
            "tod_t":[[{},{}]],"engine_times":[[{},0]],"tod_end":[{},{}]}}}}"#,
        vec![0.01f32.to_bits(); n as usize], tts[0], 100.0f32.to_bits(), at(end), n.min(end),
        f64::from(snap) * 0.01, sample(&world, phase, f64::from(snap) * 0.01), at(snap), at(end), sample(&world, phase, f64::from(end) * 0.01)
    ));
    world.insert_resource(pins);
    world.insert_resource(LoadedAt { time: 100.0, ..Default::default() });
    let Phase::Pinned(f) = tod_phase::pin(&world, world.resource::<TodClock>()) else { panic!("not pinned") };
    let steps = |f: f64, k: u32| ((f + f64::from(k) * 0.01) / f64::from(STEP)) as u32;
    let (lo, hi) = (0..333).map(|i| f64::from(i) * 1e-4).filter(|&f| [snap, end].iter().filter(|&&k| k <= n).all(|&k| steps(f, k) == steps(phase, k))).fold((1.0f64, 0.0f64), |r, f| (r.0.min(f), r.1.max(f)));
    (f64::from(f), lo, hi)
}

/// car2-damage: the snapshots allow 17 ms, the end save the first 0.5 of them.
#[test]
fn a_recorded_frames_phase_also_fits_the_end_save() {
    let (f, lo, hi) = end_save_phase(700);
    assert!(hi - lo < 0.025 && (f - (lo + hi) / 2.0).abs() < 4e-4, "{f} in {lo}..{hi}");
}

/// ai10-critters-mt: the frame records stop 56 ms before the end save.
#[test]
fn an_end_save_past_the_recorded_frames_pins_no_phase() {
    let (f, lo, hi) = end_save_phase(399);
    assert!(hi - lo > 0.028 && (f - (lo + hi) / 2.0).abs() < 4e-4, "{f} in {lo}..{hi}");
}

#[test]
fn an_observed_run_names_the_frame_that_sent_it() {
    let frame = 87.08f32;
    let p = load(&format!(r#"{{"inventory_ticks_by_user":{{"11":[1.0,2.0]}},"inventory_frames_by_user":{{"11":[null,{}]}}}}"#, frame.to_bits()));
    assert_eq!([0, 1, 2].map(|i| p.inventory.frame_of(11, i)), [None, Some(frame), None]);
    assert_eq!(p.inventory.frame_of(12, 1), None);
}

#[test]
fn pins_file_carries_world_and_gone() {
    let mut p = load(
        r#"{"spots":[{"node":1,"pos":[0,0,0],"rot":[0,0,0]}],
            "world":[{"uid":5985,"prefab":3006540952,"path":"hemp","pos":[-109.3,6.4,128.3],"rot":[0,10,0]},
                     {"uid":7087,"prefab":3006540952,"pos":[1,2,3],"rot":[0,0,0],"at":62.1}],
            "gone":[1627]}"#,
    );
    assert!(p.pins_world());
    assert!(p.take(1).is_some());
    assert_eq!(p.world.len(), 2);
    assert_eq!((p.world[0].uid, p.world[0].at), (5985, None));
    assert_eq!(p.world[1].at, Some(62.1));
    assert_eq!(p.gone, vec![1627]);
}

#[test]
fn a_recorded_stage_run_stops_where_vanillas_frames_did() {
    use crate::clocks::due::Now;
    use crate::io::grid_stage_run::StageRun;
    let mut world = World::new();
    world.insert_resource(SimTime::default());
    let at = |t: f32| t.to_bits();
    let json = serde_json::json!({"stage_runs": [
        {"count": 3, "frames": [[at(10.0), 1], [at(10.5), 2], [at(11.0), 3]]},
        {"count": 9, "frames": [[at(20.0), 9]]},
    ]});
    world.insert_resource(load(&json.to_string()));
    let jobs: Vec<Entity> = (0..3).map(|_| world.spawn_empty().id()).collect();
    let now = |game| Now { loaded: 0.0, game };
    let mut run = StageRun::start(&mut world, jobs.clone());
    assert!(run.take_due(now(9.9)).is_empty());
    assert_eq!(run.take_due(now(10.0)), jobs[..1]);
    assert!(run.take_due(now(10.4)).is_empty());
    assert!(!run.finished());
    assert_eq!(run.take_due(now(11.2)), jobs[1..], "ours' frame can span two of vanilla's");
    assert!(run.finished());
    let mut other = StageRun::start(&mut world, jobs.clone());
    assert_eq!(other.take_due(now(12.0)), jobs, "a run over another count of entities is not this one");
    let mut live = StageRun::start(&mut world, jobs.clone());
    assert_eq!(live.take_due(now(12.0)), jobs);
}

#[test]
fn conveyor_stops_are_looked_up_by_run_ordinal() {
    use crate::io::industrial::conveyor_frames::pinned_stops;
    let mut world = bevy_ecs::world::World::new();
    world.insert_resource(load(r#"{"conveyor_frames":{"32554":[[15,0,3],[17,1,0]]}}"#));
    assert_eq!(pinned_stops(&world, 32554, 15), vec![(0, 3)]);
    assert_eq!(pinned_stops(&world, 32554, 17), vec![(1, 0)], "input 0 = after the output");
    assert!(pinned_stops(&world, 32554, 16).is_empty());
    assert!(pinned_stops(&world, 32554, 0).is_empty(), "no runs counted before the pins' clock");
    assert!(pinned_stops(&world, 9, 15).is_empty());
}
