//! Predator/sea FSM graphs (structure from the decompiles' InitShared) and the root-motion
//! player's clip clock and pool.

use rsf_ai::fsm::{Fsm, Host, Status};
use rsf_ai::montage::Clip;
use rsf_ai::predator::{Kind, Leaf, croc, sea, start, tiger, wolf};
use rsf_ai::root_motion::{CurveEnv, CurveId, RootMotionEnv, RootMotionPlayer};

#[derive(Default)]
struct Mock {
    ready: bool,
}

impl Host for Mock {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = ();
    fn now(&self) -> f64 {
        0.0
    }
    fn value(&mut self, _: &'static str) -> f32 {
        0.5
    }
    fn should_refresh_fast(&mut self) -> bool {
        false
    }
    fn enter(&mut self, _: &str, _: &mut Kind, _: &()) -> Status {
        Status::NONE
    }
    fn update(&mut self, _: &str, _: &mut Kind, _: f32) -> Status {
        Status::NONE
    }
    fn exit(&mut self, _: &str, _: &mut Kind) {}
    fn eval(&mut self, l: &mut Leaf, _: &mut ()) -> bool {
        matches!(l, Leaf::IsNavmeshReady) && self.ready
    }
}

fn names(f: &Fsm<Mock>, s: &str) -> Vec<String> {
    f.find(s).map(|id| f.ancestry(id).iter().map(|i| f.states[i.0 as usize].name.clone()).collect()).unwrap_or_default()
}

fn count(f: &Fsm<Mock>, s: &str) -> (usize, usize) {
    f.find(s).map_or((usize::MAX, usize::MAX), |id| {
        let n = &f.states[id.0 as usize];
        (n.transitions.len(), n.end.len())
    })
}

#[test]
fn wolf_hierarchy() {
    let (f, h) = wolf::build::<Mock>(&wolf::WolfParams::default());
    assert_eq!(names(&f, "Combat entry"), ["Root", "Alive", "OnNavmesh", "Not hurt", "Has target", "Reachable", "No fire", "Combat entry"]);
    assert_eq!(names(&f, "Step forward")[5..], ["Reachable", "Fire", "Fire melee reac", "Step forward"]);
    assert_eq!(names(&f, "Leap away unreachable")[4..], ["Has target", "Unreachable", "Leap away unreachable"]);
    assert_eq!(names(&f, "AttackUnreachable"), ["Root", "Alive", "AttackUnreachable"]);
    assert_eq!(names(&f, "WolfHurt"), ["Root", "Alive", "OnNavmesh", "WolfHurt"]);
    assert_eq!(count(&f, "Alive"), (2, 0));
    assert_eq!(count(&f, "Roaming"), (3, 1));
    assert_eq!(count(&f, "WolfHurt"), (0, 8));
    // AddTickBranchingTrans adds two
    assert_eq!(count(&f, "Fire melee reac"), (2, 0));
    assert_eq!(count(&f, "Go to last destination"), (2, 4));
    assert_eq!(f.states[h.hurt_state.0 as usize].name, "WolfHurt");
}

#[test]
fn wolf_prefab_data() -> Result<(), String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai/prefabs-26139947.jsonl")).map_err(|e| e.to_string())?;
    let prefabs = rsf_ai::prefab::load(&text);
    let p = prefabs["Wolf2"].wolf.clone().ok_or("no Wolf2FSM.InitShared record")?;
    assert_eq!((p.reac_circle_radius, p.flee_desired_distance), (6.0, 60.0));
    assert_eq!(prefabs["Wolf2"].senses.team.as_ref().map(|t| t.name.as_str()), Some("NPCTeam_Wolf"));
    let (f, h) = wolf::build::<Mock>(&p);
    assert_eq!(f.states[h.hurt_state.0 as usize].name, "Hurt");
    assert_eq!(names(&f, "Reac circle")[..4], ["Root", "Alive", "OnNavmesh", "Not hurt"]);
    assert!(f.find("Approach food").is_some() && f.find("Leap away unreachable").is_some());
    assert!(prefabs.values().filter(|q| q.wolf.is_some()).count() == 1);
    let w = &prefabs["Wolf2"];
    assert!(w.clip_length("wolf_bark").is_some_and(|l| l > 0.0) && w.clip_length("wolf_run_atk_rm_InPlace").is_some_and(|l| l > 0.0));
    assert_eq!(w.clip_length("wolf_run_atk_rm_RootMotionData"), None, "a RootMotionData plays its inPlaceAnimation");
    assert_eq!(w.clip_length("wolf_idle_1"), Some(f32::from_bits(0x411d_5556)), "randomIdle.animations.*: by index");
    let clip = w.root_motion_clip("wolf_run_atk_rm_RootMotionData").ok_or("no in-place clip")?;
    assert_eq!((clip.name.as_str(), Some(clip.length)), ("wolf_run_atk_rm_InPlace", w.clip_length("wolf_run_atk_rm_InPlace")));
    let offset = "\"AnimPlayer.rootBoneLocalZOffset\":\"0x00000000\"";
    assert!(text.lines().any(|l| l.contains(rsf_ai::prefab::WOLF_INIT_SHARED) && l.contains(offset)), "ai-gen2-init writes the RootMotionPlayer field");
    assert_eq!(w.root_bone_local_z_offset, 0.0);
    let frog = &prefabs["Frog"];
    let c = frog.critter.ok_or("no FrogFSM.InitShared record")?;
    assert_eq!((c.idle, c.interest_topology), (rsf_ai::animal::critter_fsm::frog_idle(), frog.topology));
    assert_eq!(frog.senses.team.as_ref().map(|t| t.name.as_str()), Some("NPCTeam_Critters"));
    let j = &prefabs["Jellyfish"];
    assert_eq!((j.sea, j.wolf.is_none(), j.critter.is_none()), (Some(rsf_ai::prefab::Sea::Jellyfish), true, true));
    assert_eq!(j.senses.team.as_ref().map(|t| t.name.as_str()), Some("NPCTeam_Crabs"));
    Ok(())
}

#[test]
fn wolf_bodies_from_prefab() -> Result<(), String> {
    use rsf_ai::fsm::states::SPRINT;
    use rsf_ai::predator::bodies::{Bodies, Body};
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai/prefabs-26139947.jsonl")).map_err(|e| e.to_string())?;
    let prefabs = rsf_ai::prefab::load(&text);
    let w = &prefabs["Wolf2"];
    let p = w.wolf.clone().ok_or("no Wolf2FSM.InitShared record")?;
    let (f, _) = wolf::build::<Mock>(&p);
    let mut b = Bodies::build(f.states.iter().map(|s| (s.name.as_str(), &s.data)), |n| w.states.get(&p.record_name(n)));
    match b.get_mut("Reac circle") {
        Some(Body::Circle(c)) => assert_eq!((c.radius, c.speed), (6.0, 4)),
        o => return Err(format!("Reac circle: {o:?}")),
    }
    match b.get_mut("Combo circle") {
        Some(Body::Circle(c)) => assert_eq!((c.radius, c.speed), (2.0, SPRINT), "InitShared's code-only circle"),
        o => return Err(format!("Combo circle: {o:?}")),
    }
    for n in ["Attack", "Attack fire"] {
        match b.get_mut(n) {
            Some(Body::Attack(a)) => {
                assert_eq!((a.damage, a.delay, a.damage_type, a.align_to_target, a.play.base.face_target), (30.0, 0.5, 14, true, true));
                assert_eq!((a.play.animation.as_deref(), a.play.rm), (Some("wolf_run_atk_rm_RootMotionData"), true), "{n}: a clone keeps its source's fields");
            }
            o => return Err(format!("{n}: {o:?}")),
        }
    }
    match b.get_mut("Step forward") {
        Some(Body::Move(m)) => assert_eq!((m.gait, m.deceleration, m.off_navmesh_radius), (1, 6.0, None)),
        o => return Err(format!("Step forward: {o:?}")),
    }
    match b.get_mut("Flee fire after attack") {
        Some(Body::Flee(fl)) => assert_eq!((fl.distance, fl.desired_distance), (8.0, 16.0)),
        o => return Err(format!("Flee fire after attack: {o:?}")),
    }
    match b.get_mut("Hurt") {
        Some(Body::Hurt(h)) => assert_eq!((h.play.animation.as_deref(), h.weak_hit.as_deref(), h.stagger_ratio), (None, Some("wolf_run_hit_rm_RootMotionData"), 0.5)),
        o => return Err(format!("Hurt: {o:?}")),
    }
    match b.get_mut("Sleep") {
        Some(Body::Loop(l)) => assert_eq!((l.start.as_deref(), l.looping.as_deref(), l.stop.as_deref(), l.min_duration, l.max_duration), (Some("wolf_idle_to_sleep"), Some("wolf_sleeping"), Some("wolf_wakeup"), 7.0, 14.0)),
        o => return Err(format!("Sleep: {o:?}")),
    }
    match b.get_mut("Bark") {
        Some(Body::Play(pl)) => assert_eq!((pl.animation.as_deref(), pl.base.face_target), (Some("wolf_bark"), true)),
        o => return Err(format!("Bark: {o:?}")),
    }
    match b.get_mut("Random idle") {
        Some(Body::Random(r)) => assert_eq!(r.animations.first().map(String::as_str), Some("scratch_ear")),
        o => return Err(format!("Random idle: {o:?}")),
    }
    assert!(matches!(b.get_mut("Flee fire"), Some(Body::FleeFire(_))) && matches!(b.get_mut("Root"), Some(Body::None)));
    Ok(())
}

#[test]
fn flee_fire_distance_by_executions() {
    use rsf_ai::fsm::states::fire::FleeFire;
    use rsf_ai::math::remap_clamped;
    let ff = FleeFire::new(Default::default());
    let d: Vec<f32> = (0..4).map(|n| remap_clamped(n as f32, 0.0, ff.max_executions_before_min_dist as f32, ff.max_distance, ff.min_distance)).collect();
    assert_eq!(d, [20.0, 14.0, 8.0, 8.0]);
}

#[test]
fn gen2_team_lines() -> Result<(), String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai/prefabs-26139947.jsonl")).map_err(|e| e.to_string())?;
    let t = rsf_ai::prefab::teams(&text);
    // Sheep.prefab, Chicken.prefab, Chicken.tutorial.prefab (gen2.json prefabID)
    assert_eq!(t.get(&3201203472).map(String::as_str), Some("NPCTeam_Livestock"));
    assert_ne!(t.values().filter(|n| n.starts_with("NPCTeam_Chicken")).collect::<std::collections::HashSet<_>>().len(), 1);
    assert!(!rsf_ai::prefab::load(&text).contains_key("Sheep"), "a team line alone gives no prefab (no brain)");
    Ok(())
}

#[test]
fn tiger_hierarchy() {
    let (f, _) = tiger::build::<Mock>(&tiger::TigerParams::default());
    assert_eq!(names(&f, "Observe"), ["Root", "Alive", "OnNavmesh", "Not hurt", "Has target", "Ready to strike", "Observe"]);
    assert_eq!(names(&f, "Flee"), ["Root", "Alive", "OnNavmesh", "Not hurt", "Flee"]);
    assert_eq!(names(&f, "FleeToHide")[4..], ["Has target", "FleeToHide"]);
    assert_eq!(names(&f, "DragCorpse")[4..], ["Food", "DragCorpse"]);
    assert_eq!(count(&f, "Ready to strike"), (5, 0));
    assert_eq!(count(&f, "Go to last destination slow"), (4, 2));
    assert!(f.find("Step forward").is_none());
}

#[test]
fn croc_hierarchy() {
    let (f, _) = croc::build::<Mock>(&croc::CrocParams::default());
    assert_eq!(names(&f, "CrocIntimidate"), ["Root", "Alive", "OnNavmesh", "Has target", "Reachable", "CrocIntimidate"]);
    assert_eq!(names(&f, "MoveToFoundation")[3..], ["Has target", "MoveToFoundation"]);
    assert_eq!(names(&f, "TryAmbushUnderwater"), ["Root", "Alive", "OnNavmesh", "TryAmbushUnderwater"]);
    assert_eq!(count(&f, "CrocCharge"), (6, 1));
    assert_eq!(count(&f, "CrocIntimidate"), (5, 1));
    assert_eq!(count(&f, "Roaming"), (3, 0));
}

/// The repo's prefab data (ai-gen2-init `Crocodile`): the serialized `_Name`s name the graph's
/// states, each with its own record (the four `State_AttackWithTracking` fields included).
#[test]
fn croc_prefab_names_states() -> Result<(), String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai/prefabs-26139947.jsonl")).map_err(|e| e.to_string())?;
    let p = rsf_ai::prefab::load(&text).remove("Crocodile").ok_or("no Crocodile prefab")?;
    let c = p.croc.as_ref().ok_or("no CrocodileFSM.InitShared")?;
    assert_eq!(c.name("bellyFlop"), "belly flop");
    assert_eq!(c.name("staticAttack"), "Static attack");
    let (f, _) = croc::build::<Mock>(c);
    let bodies = rsf_ai::predator::bodies::Bodies::build(f.states.iter().map(|s| (s.name.as_str(), &s.data)), |n| p.states.get(n));
    for n in ["belly flop", "Static attack", "intimidate snap", "Swim attack", "Flee", "DiveRoam"] {
        assert!(p.states.contains_key(n), "{n}");
        assert!(bodies.by_name.iter().any(|b| b.0 == n), "{n}");
    }
    Ok(())
}

#[test]
fn sea_graphs_start_spawning() {
    let mut m = Mock::default();
    let (mut f, h) = sea::build_jellyfish::<Mock>();
    assert_eq!(names(&f, "Drift"), ["Root", "Alive", "Can drift", "Drift"]);
    start(&mut f, &mut m, h.spawning);
    assert_eq!(f.current_name(), Some("Spawning"));
    let (f, _) = sea::build_sea_turtle::<Mock>();
    assert_eq!(names(&f, "Flee"), ["Root", "Alive", "Flee"]);
    assert_eq!(count(&f, "Can flee"), (2, 0));
}

#[test]
fn wolf_starts_on_navmesh_ready() {
    let mut m = Mock { ready: true };
    let (mut f, h) = wolf::build::<Mock>(&wolf::WolfParams::default());
    start(&mut f, &mut m, h.wait);
    assert_eq!(f.current_name(), Some("WaitForNavMesh"));
    assert!(f.running);
}

#[derive(Default)]
struct Rm {
    rpcs: Vec<String>,
    paused: i32,
    ticking: bool,
    dt: f32,
}

impl RootMotionEnv for Rm {
    fn position(&mut self) -> [f32; 3] {
        [0.0; 3]
    }
    fn set_position(&mut self, _: [f32; 3]) {}
    fn rotation(&mut self) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }
    fn set_rotation(&mut self, _: [f32; 4]) {}
    fn delta_time(&mut self) -> f32 {
        self.dt
    }
    fn npc2_moves_on_navmesh(&mut self) -> Option<bool> {
        None
    }
    fn agent_pause(&mut self) {
        self.paused += 1;
    }
    fn agent_unpause(&mut self) {
        self.paused -= 1;
    }
    fn agent_move(&mut self, _: [f32; 3]) {}
    fn world_to_nav(&mut self, p: [f32; 3]) -> [f32; 3] {
        p
    }
    fn rpc_play_montage_delayed(&mut self, hash: i32) {
        self.rpcs.push(format!("play {hash}"));
    }
    fn rpc_play_additive(&mut self, hash: i32) {
        self.rpcs.push(format!("additive {hash}"));
    }
    fn rpc_stop_montage(&mut self) {
        self.rpcs.push("stop".into());
    }
    fn string_to_hash(&self, name: &str) -> i32 {
        name.len() as i32
    }
    fn invoke_repeating_tick(&mut self) {
        self.ticking = true;
    }
    fn cancel_tick(&mut self) {
        self.ticking = false;
    }
    fn log_issues(&self) -> bool {
        false
    }
    fn log_error(&mut self, _: String) {}
}

impl CurveEnv for Rm {
    fn curve_eval(&mut self, _: CurveId, _: f32) -> f32 {
        0.0
    }
    fn curve_len(&mut self, _: CurveId) -> i32 {
        0
    }
}

#[test]
fn clip_plays_until_quarter_second_before_its_end() {
    let mut env = Rm { dt: 0.1, ..Default::default() };
    let mut p = RootMotionPlayer::default();
    let clip = Clip { name: "bite".into(), length: 1.0 };
    let h = p.play_clip(&mut env, clip.clone(), 1.0, true);
    assert_eq!(env.rpcs, ["play 4"]);
    assert_eq!((env.paused, env.ticking), (1, true));
    let mut ticks = 0;
    while p.current.is_some() {
        p.play_server_tick(&mut env);
        ticks += 1;
    }
    // 0.1 steps: elapsed 0.8 is the first not below 1 - 0.25
    assert_eq!(ticks, 8);
    assert_eq!((env.paused, env.ticking), (0, false));
    assert!(!p.state(h).is_some_and(|s| s.is_playing));
    let mut slot = Some(h);
    p.stop_and_return(&mut env, &mut slot, true);
    assert_eq!(slot, None);
    // the freed state is reused, reset
    let h2 = p.play_clip(&mut env, clip, 2.0, false);
    assert_eq!(h2, h);
    assert_eq!(p.state(h2).map(|s| (s.playback_speed, s.elapsed, s.pause_agent)), Some((2.0, 0.0, false)));
    assert_eq!(env.paused, 0);
}

#[test]
fn playing_a_second_clip_interrupts_the_first() {
    let mut env = Rm { dt: 0.1, ..Default::default() };
    let mut p = RootMotionPlayer::default();
    let a = p.play_clip(&mut env, Clip { name: "a".into(), length: 1.0 }, 1.0, true);
    let b = p.play_clip(&mut env, Clip { name: "bb".into(), length: 1.0 }, 1.0, true);
    assert_ne!(a, b);
    assert_eq!(env.rpcs, ["play 1", "stop", "play 2"]);
    assert_eq!(env.paused, 1);
    assert_eq!(p.current, Some(b));
}

#[test]
fn roam_home_radius_scales_from_the_authored_value() {
    let mut r = rsf_ai::animal::states::Roam::default();
    let mut authored = -1.0;
    r.set_home_radius_scale(&mut authored, 0.5);
    r.set_home_radius_scale(&mut authored, 2.0);
    assert_eq!((authored, r.home_radius), (50.0, 50.0));
    r.set_home_radius_scale(&mut authored, 0.25);
    assert_eq!(r.home_radius, 12.5);
}
