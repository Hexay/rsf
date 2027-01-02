//! A scientist's shots (`NpcShootingComponent.Update`) against a vanilla fight (data/vectors/server/sci2-hide/shots.json):
//! from where the guard stands, where it believes its target to be and `UnityEngine.Random`'s state, each shot's miss,
//! spread, muzzle, ray and burst, and the random state after it, must be vanilla's by bits.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rsf_ai::math::{self, V3};
use rsf_ai::rng::UnityRandom;
use rsf_ai::scientist::shooting::{Ammo, ShootEnv, Shooting, TargetPlayer, Weapon, update};
use rsf_ai::vision::Status;
use serde_json::Value;

use super::scientist_hide::{bits, read};

/// The MP5's `effectiveRange` and `repeatDelay`; a player's `bounds.extents`.
const RANGE: f32 = 20.0;
const REPEAT: f32 = 0.1;
const PLAYER: V3 = [0.5, 0.9, 0.5];

fn floats<const N: usize>(v: &Value) -> [f32; N] {
    bits::<N>(v).map(f32::from_bits)
}

fn float(v: &Value) -> f32 {
    f32::from_bits(u32::try_from(v.as_u64().unwrap()).unwrap())
}

/// What one shot asks of the world, answered as the recording has it, and what it did.
struct Shot<'a> {
    e: &'a Value,
    rng: UnityRandom,
    contents: i32,
    running: bool,
    asked_line: Option<[V3; 2]>,
    fired: Option<[V3; 2]>,
}

impl ShootEnv for Shot<'_> {
    fn now(&self) -> f64 {
        f64::from(float(&self.e["now"]))
    }
    fn is_server(&self) -> bool {
        true
    }
    fn weapon_parented(&self) -> bool {
        true
    }
    fn log_issues(&self) -> bool {
        false
    }
    fn log_error(&mut self, msg: String) {
        panic!("{msg}")
    }
    fn dead(&self) -> bool {
        false
    }
    fn weapon(&self) -> Option<Weapon> {
        Some(Weapon { ammo: Ammo::Projectile { contents: self.contents, built_in_size: 30 }, effective_range: RANGE, repeat_delay: REPEAT })
    }
    fn server_is_reloading(&self) -> bool {
        false
    }
    fn has_attack_cooldown(&self) -> bool {
        false
    }
    fn lights_on(&self) -> bool {
        false
    }
    fn set_lights_on(&mut self, _: bool) {}
    fn is_night(&self) -> bool {
        false
    }
    fn is_day(&self) -> bool {
        true
    }
    fn find_target(&mut self) -> Option<u64> {
        Some(1)
    }
    fn visibility_status(&mut self, _: u64) -> Option<Status> {
        Some(Status { clarity: 2.0, time_visible: 1.0, ..Status::default() })
    }
    fn find_lkp(&mut self, _: u64, height_offset: bool, _: bool, _: bool) -> Option<V3> {
        let [x, y, z]: V3 = floats(&self.e["lkp"]);
        Some([x, if height_offset { (f64::from(y) + 1.5) as f32 } else { y }, z])
    }
    fn agent_sprinting(&self) -> bool {
        false
    }
    fn position(&self) -> V3 {
        floats(&self.e["position"])
    }
    fn rotation(&self) -> [f32; 4] {
        floats(&self.e["rotation"])
    }
    fn scale(&self) -> V3 {
        [1.0; 3]
    }
    fn eye_position(&self) -> V3 {
        math::add(self.position(), [0.0, 1.5, 0.0])
    }
    fn bounds_extents(&self, _: u64) -> V3 {
        PLAYER
    }
    fn target_player(&self, _: u64) -> Option<TargetPlayer> {
        Some(TargetPlayer { running: self.running, estimated_velocity: floats(&self.e["velocity"]), estimated_speed: float(&self.e["speed"]) })
    }
    fn line_occluded(&mut self, a: V3, b: V3) -> bool {
        self.asked_line = Some([a, b]);
        !self.e["clear"].as_bool().unwrap_or(true)
    }
    fn range_int(&mut self, _: &'static str, min: i32, max: i32) -> i32 {
        self.rng.range_int(min, max)
    }
    fn range(&mut self, _: &'static str, min: f32, max: f32) -> f32 {
        self.rng.range(min, max)
    }
    fn value(&mut self, _: &'static str) -> f32 {
        self.rng.value()
    }
    /// The gun's own draws: from the recording, when ours stands where vanilla's did before it.
    fn server_use(&mut self, _: f32, origin: V3, forward: V3) {
        if self.rng.s == bits(&self.e["s_spread"]) {
            self.rng.s = bits(&self.e["s_shot"]);
        }
        self.contents -= 1;
        self.fired = Some([origin, forward]);
    }
    fn server_reload(&mut self) {}
    fn client_rpc(&mut self, _: &'static str) {}
    fn on_npc_weapon_shot(&mut self, _: u64, _: V3) {}
}

/// What of the shot isn't vanilla's.
fn differences(e: &Value, running: bool) -> Vec<String> {
    let offset = if e["ent"] == 29092 { [0.25, 1.0, 0.77] } else { [0.25, 1.4, 0.71] };
    let burst = |k: &str| [0, 1].map(|i| f64::from_bits(e[k][i].as_u64().unwrap()));
    let [burst_end_time, next_burst_begin_time] = burst("burst");
    let allow_being_accurate = e["accurate"].as_bool().unwrap();
    let mut s = Shooting { offset, burst_end_time, next_burst_begin_time, allow_being_accurate, ..Shooting::default() };
    let contents = i32::try_from(e["contents"].as_i64().unwrap()).unwrap();
    let mut shot = Shot { e, rng: UnityRandom { s: bits(&e["s0"]) }, contents, running, asked_line: None, fired: None };
    update(&mut s, &mut shot);
    let mut wrong = Vec::new();
    let mut check = |what: &str, ours: Option<V3>, vanilla: &Value| {
        if ours.map(|v| v.map(f32::to_bits)) != (!vanilla.is_null()).then(|| bits(vanilla)) {
            wrong.push(format!("{what} {ours:?}, vanilla {:?}", (!vanilla.is_null()).then(|| floats::<3>(vanilla))));
        }
    };
    check("line from", shot.asked_line.map(|l| l[0]), if e["aim"].is_null() { &Value::Null } else { &e["muzzle"] });
    check("line to", shot.asked_line.map(|l| l[1]), &e["aim"]);
    check("origin", shot.fired.map(|f| f[0]), &e["origin"]);
    check("forward", shot.fired.map(|f| f[1]), &e["forward"]);
    if shot.rng.s != bits(&e["s1"]) {
        wrong.push("draws".into());
    }
    let (ours, vanilla) = ([s.burst_end_time, s.next_burst_begin_time], burst("burst_after"));
    if shot.contents > 0 && ours.map(f64::to_bits) != vanilla.map(f64::to_bits) {
        wrong.push(format!("burst {ours:?}, vanilla {vanilla:?}"));
    }
    wrong
}

#[test]
fn a_guards_shots_are_vanillas() {
    let shots = read("shots.json");
    let mut wrong = Vec::new();
    for e in &shots {
        // whether the player ran is not recorded: a walking one and a running one are tried
        let d = [false, true].map(|running| differences(e, running));
        if d.iter().all(|d| !d.is_empty()) {
            wrong.push(format!("{} f{}: {}", e["ent"], e["frame"], d[0].join("; ")));
        }
    }
    assert!(wrong.is_empty(), "{} of {} shots differ:\n{}", wrong.len(), shots.len(), wrong.join("\n"));
}
