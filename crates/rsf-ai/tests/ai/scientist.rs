//! Scientist2FSM graph: structure from the decompile's InitShared, and the no-target cycle.

use rsf_ai::fsm::{Fsm, Host, Status};
use rsf_ai::scientist::target::Payload;
use rsf_ai::scientist::{Kind, Leaf, graph};

#[derive(Default)]
struct Mock {
    now: f64,
    ready: bool,
    path_done: bool,
    draws: Vec<&'static str>,
}

impl Host for Mock {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = Payload;
    fn now(&self) -> f64 {
        self.now
    }
    fn value(&mut self, site: &'static str) -> f32 {
        self.draws.push(site);
        0.5
    }
    fn should_refresh_fast(&mut self) -> bool {
        false
    }
    fn enter(&mut self, _: &str, _: &mut Kind, _: &Payload) -> Status {
        Status::NONE
    }
    fn update(&mut self, _: &str, k: &mut Kind, _: f32) -> Status {
        if *k == Kind::Patrol && self.path_done { Status::SUCCESS } else { Status::NONE }
    }
    fn exit(&mut self, _: &str, _: &mut Kind) {}
    fn eval(&mut self, l: &mut Leaf, _: &mut Payload) -> bool {
        matches!(l, Leaf::IsNavmeshReady) && self.ready
    }
}

fn names(f: &Fsm<Mock>, s: &str) -> Vec<String> {
    f.find(s).map(|id| f.ancestry(id).iter().map(|i| f.states[i.0 as usize].name.clone()).collect()).unwrap_or_default()
}

#[test]
fn hierarchy_and_transition_counts() {
    let (f, _) = graph::build::<Mock>();
    assert_eq!(names(&f, "Idle"), ["Root", "Alive", "OnNavmesh", "No target", "Idle"]);
    assert_eq!(
        names(&f, "StayInCover"),
        ["Root", "Alive", "OnNavmesh", "Has target", "Ready to assist rush", "Looking for grenade opportunities", "StayInCover"]
    );
    assert_eq!(names(&f, "SearchPastLKP")[4..], ["Ready to assist rush", "Searching", "SearchPastLKP"]);
    assert_eq!(names(&f, "ScientistRush")[3..], ["Has target", "ScientistRush"]);
    let count = |s: &str| {
        f.find(s).map_or((usize::MAX, usize::MAX), |id| {
            let n = &f.states[id.0 as usize];
            (n.transitions.len(), n.end.len())
        })
    };
    assert_eq!(count("Alive"), (2, 0));
    assert_eq!(count("No target"), (3, 0));
    assert_eq!(count("DogFight"), (3, 1));
    assert_eq!(count("MoveToCoverHiddenFromTarget"), (3, 3));
    assert_eq!(count("StayInCover"), (5, 0));
    assert_eq!(count("MoveToPointWithLosOnTarget"), (2, 3));
    assert_eq!(count("Searching"), (4, 1));
    assert_eq!(count("ScientistRush"), (2, 2));
}

#[test]
fn no_target_cycle() {
    let mut h = Mock::default();
    let (mut f, hd) = graph::build::<Mock>();
    graph::start(&mut f, &mut h);
    assert_eq!(f.current_name(), Some("WaitForNavMesh"));
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("WaitForNavMesh"));
    h.ready = true;
    h.now = 0.5;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Patrol"));
    assert!(h.draws.is_empty());
    h.path_done = true;
    h.now = 1.0;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Idle"));
    assert_eq!(h.draws, ["Rust.Ai.Gen2.Trans_ElapsedTimeRandomized.OnStateEnter"]);
    h.path_done = false;
    // duration = 1 + 0.5 * 9
    h.now = 5.4;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Idle"));
    h.now = 6.6;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Patrol"));
    f.trigger(h.now, hd.death, None);
    h.now = 7.2;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("ScientistDead"));
}
