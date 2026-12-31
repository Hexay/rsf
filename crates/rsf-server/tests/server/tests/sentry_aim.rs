//! A bandit sentry's gun over vanilla's recorded `AutoTurret.UpdateAiming` steps (accept-fire-v1, sentry 23947 finding a target).

use serde_json::json;

use crate::clocks::pins::ClockPins;
use crate::clocks::reads::{SENTRY_AIM, aim_steps, has_aim_steps};
use crate::clocks::sentry::geom::{BANDIT, aim_speed, update_aiming};
use crate::clocks::sentry::scan::entered;
use crate::clocks::sentry::scan_clock::{Recorded, ScanClock};
use crate::clocks::sentry::trigger::{Contents, ENTER, HELD, LEAVE};
use rsf_physics::{Quat, v3};

#[test]
fn a_bandit_gun_turns_as_vanillas_did() {
    let root = Quat { x: 0.0, y: 0.9402716, z: 0.0, w: -0.34042525 };
    let aim = v3(-0.6574966, -0.042302277, -0.7522691);
    let mut gun = Some(Quat { x: -5.625967e-8, y: -0.35051322, z: -2.5616831e-8, w: 0.9365578 });
    let vanilla = [
        (0.043239, Quat { x: 0.0139613645, y: -0.11695872, z: -0.00016433875, w: 0.99303865 }),
        (0.0403339, Quat { x: 0.018486893, y: -0.036690593, z: -0.00021759974, w: 0.99915564 }),
    ];
    for (dt, want) in vanilla {
        update_aiming(&BANDIT, root, &mut gun, aim, aim_speed(true), dt);
        assert_eq!(gun, Some(want), "after {dt} s");
    }
}

/// accept-fire-v1, sentry 23947: spawned in vanilla's frame at 28.4365, the physics step at 28.4375 ran in the next one.
/// Vanilla found its target in the frame at 35.4948; a timer on ours' own steps, or from the frame of the spawn, is late or early.
#[test]
fn a_spawned_sentrys_scan_timer_runs_on_vanillas_frames() {
    let frames = [28.4296f32, 28.4365, 28.4719, 28.4801, 29.4699, 29.4738, 30.474, 30.478, 31.479, 31.4829, 32.4829];
    let frames: Vec<u32> = frames.iter().map(|t| t.to_bits()).collect();
    let mut clock = ScanClock::spawned(28.375);
    let mut scans = Vec::new();
    for ours in [28.4375f32, 28.453, 28.4724, 28.4801, 29.4745, 30.4742, 31.4795, 31.483] {
        let step = (ours * 16.0).floor() / 16.0;
        let rec = Recorded { frames: &frames, ..Default::default() };
        clock.look(rec, ours);
        if clock.new_step(step) && scans.is_empty() {
            clock.set_dirty(Some(step));
        }
        scans.extend(clock.scan(rec, true));
    }
    assert_eq!(scans, [28.4719, 29.4738, 30.474, 31.479]);
}

/// `lastScanTime` is `realtimeSinceStartupAsDouble`: a stall between two scans brings the next one forward in `Time.time`.
#[test]
fn a_sentrys_scan_timer_runs_on_real_time() {
    let ours: Vec<f32> = (0u8..10).map(|k| 10.0 + f32::from(k) * 0.25).collect();
    let frames: Vec<u32> = ours.iter().map(|t| t.to_bits()).collect();
    let rec = Recorded { frames: &frames, skews: &[(10.5f32.to_bits(), 40.35)], skew: 40.0 };
    let mut clock = ScanClock::default();
    let scans: Vec<f32> = ours[..9].iter().filter_map(|&t| {
        clock.look(rec, t);
        clock.scan(rec, true)
    }).collect();
    assert_eq!(scans, [10.0, 10.75, 11.75]);
}

/// `OnEntityEnterTrigger`: `entity is BasePlayer`, so an NPC sets `authDirty` as well.
#[test]
fn an_npc_entering_a_sentrys_trigger_makes_it_scan() {
    let mut world = bevy_ecs::prelude::World::new();
    let (npc, other) = (world.spawn(crate::npc::Npc::default()).id(), world.spawn_empty().id());
    assert!(entered(&world, &[other], &[other, npc]));
    assert!(!entered(&world, &[npc], &[npc, other]));
}

fn triggers(rows: &[(f32, &str, &[u32])]) -> std::collections::VecDeque<crate::clocks::pins::Tick> {
    let rows: Vec<_> = rows.iter().map(|(tt, state, rts)| json!({"t": 0.0, "tt": tt.to_bits(), "state": state, "rts": rts})).collect();
    serde_json::from_value(json!(rows)).unwrap()
}

/// accept-more-v1, sentry 1084: the NPC entered at the physics step 135.3125 (vanilla's scans then: 135.3156, 136.3188).
#[test]
fn a_recorded_entry_makes_the_sentry_scan_in_vanillas_frame() {
    let mut world = bevy_ecs::prelude::World::new();
    let npc = world.spawn(crate::npc::Npc::default()).id();
    world.init_resource::<crate::entity::NetIndex>();
    world.resource_mut::<crate::entity::NetIndex>().0.insert(crate::entity::NetId(26169), npc);
    let scanned = 134.9f64.to_bits();
    let half = |bits: u64| u32::try_from(bits & 0xffff_ffff).unwrap();
    let mut q = triggers(&[(135.0, HELD, &[half(scanned >> 32), half(scanned), 0, 0, 7]), (135.3125, ENTER, &[26169]), (136.0, LEAVE, &[7])]);
    let frames = [135.29f32, 135.3156, 135.33, 136.3105, 136.3188, 136.33];
    let bits: Vec<u32> = frames.iter().map(|t| t.to_bits()).collect();
    let rec = Recorded { frames: &bits, ..Default::default() };
    let (mut clock, mut held) = (ScanClock::default(), Contents::default());
    let scans: Vec<f32> = frames[..5].iter().filter_map(|&t| {
        clock.look(rec, t);
        held.follow(&world, &mut clock, &mut q, t);
        clock.scan(rec, !held.is_empty())
    }).collect();
    assert_eq!(scans, [135.3156, 136.3188]);
    assert_eq!(held.entities(&world), [npc]);
    assert!(q.is_empty());
}

/// `HashSet<BaseEntity>`'s order picks the target: a freed slot is taken before a new one, and a later mark changes nothing.
#[test]
fn recorded_trigger_contents_keep_vanillas_order() {
    let (world, mut clock, mut held) = (bevy_ecs::prelude::World::new(), ScanClock::default(), Contents::default());
    let mut q = triggers(&[
        (1.0, HELD, &[0, 0, 0, 0, 1, 2, 3]),
        (1.1, LEAVE, &[1]),
        (1.2, LEAVE, &[3]),
        (1.3, ENTER, &[4]),
        (1.4, ENTER, &[5]),
        (1.5, ENTER, &[6]),
        (1.6, HELD, &[0, 0, 0, 0, 9]),
    ]);
    held.follow(&world, &mut clock, &mut q, 2.0);
    assert_eq!(held.ids().collect::<Vec<_>>(), [5, 2, 4, 6]);
}

/// `private bool targetVisible = true;`: a turret aims at its first target before its own first look at it.
#[test]
fn a_new_player_turret_takes_its_target_for_visible() {
    let kind = rsf_io::kind::of_type("AutoTurret");
    assert!(matches!(kind, Some(rsf_io::kind::Kind::AutoTurret(t)) if t.target_visible));
}

#[test]
fn a_sentrys_steps_are_taken_once_and_only_after_the_save() {
    let step = |tt: f32, dt: f32| json!({"t": 0.0, "tt": tt.to_bits(), "state": SENTRY_AIM, "rts": [dt.to_bits()]});
    let mut pins: ClockPins = serde_json::from_value(json!({"real_read": {"9": [step(1.0, 0.01), step(2.0, 0.02), step(3.0, 0.03)]}})).unwrap();
    let q = pins.real_read.get_mut("9").unwrap();
    let at = |game| crate::clocks::due::Now { loaded: 1.5, game };
    assert_eq!(aim_steps(q, at(2.5)), [[0.02]]);
    assert!(aim_steps(q, at(2.5)).is_empty() && has_aim_steps(q));
}
