//! Predator/sea FSM graphs (structure from the decompiles' InitShared) and the root-motion
//! player's clip clock and pool.

use rsf_ai::fsm::{Fsm, Host, Status};
use rsf_ai::montage::Clip;
use rsf_ai::predator::{Kind, Leaf, croc, sea, start, tiger, wolf};
use rsf_ai::root_motion::{CurveId, RootMotionEnv, RootMotionPlayer};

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
    let j = &prefabs["Jellyfish"];
    assert_eq!((j.sea, j.wolf.is_none(), j.critter.is_none()), (Some(rsf_ai::prefab::Sea::Jellyfish), true, true));
    assert_eq!(j.senses.team.as_ref().map(|t| t.name.as_str()), Some("NPCTeam_Crabs"));
    Ok(())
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
    let (f, _) = croc::build::<Mock>();
    assert_eq!(names(&f, "CrocIntimidate"), ["Root", "Alive", "OnNavmesh", "Has target", "Reachable", "CrocIntimidate"]);
    assert_eq!(names(&f, "MoveToFoundation")[3..], ["Has target", "MoveToFoundation"]);
    assert_eq!(names(&f, "TryAmbushUnderwater"), ["Root", "Alive", "OnNavmesh", "TryAmbushUnderwater"]);
    assert_eq!(count(&f, "CrocCharge"), (6, 1));
    assert_eq!(count(&f, "CrocIntimidate"), (5, 1));
    assert_eq!(count(&f, "Roaming"), (3, 0));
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
    fn curve_eval(&mut self, _: CurveId, _: f32) -> f32 {
        0.0
    }
    fn curve_len(&mut self, _: CurveId) -> i32 {
        0
    }
    fn log_issues(&self) -> bool {
        false
    }
    fn log_error(&mut self, _: String) {}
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
