//! Scientist2FSM graph: structure from the decompile's InitShared, and the no-target cycle.

use rsf_ai::fsm::{Fsm, Host, Status};
use rsf_ai::scientist::graph::Class;
use rsf_ai::scientist::target::Payload;
use rsf_ai::scientist::{Kind, Leaf, Voiceline, graph};

#[derive(Default)]
struct Mock {
    now: f64,
    ready: bool,
    path_done: bool,
    draws: Vec<&'static str>,
    /// The guards that hold, besides `ready`'s.
    holds: Vec<Leaf>,
    /// The state kind that ends.
    ends: Option<Kind>,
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
        let done = (*k == Kind::Patrol && self.path_done) || self.ends == Some(*k);
        if done { Status::SUCCESS } else { Status::NONE }
    }
    fn exit(&mut self, _: &str, _: &mut Kind) {}
    fn eval(&mut self, l: &mut Leaf, _: &mut Payload) -> bool {
        (matches!(l, Leaf::IsNavmeshReady) && self.ready) || self.holds.contains(l)
    }
}

fn names(f: &Fsm<Mock>, s: &str) -> Vec<String> {
    f.find(s).map(|id| f.ancestry(id).iter().map(|i| f.states[i.0 as usize].name.clone()).collect()).unwrap_or_default()
}

#[test]
fn hierarchy_and_transition_counts() {
    let (f, _) = graph::build::<Mock>(Class::Plain);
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

/// The states `f` is in, a second apart, while the guards of each step hold and its state ends.
fn walk(f: &mut Fsm<Mock>, h: &mut Mock, steps: &[(&[Leaf], Option<Kind>)]) -> Vec<String> {
    let mut seen = Vec::new();
    for (holds, ends) in steps {
        h.now += 1.1;
        (h.holds, h.ends) = (holds.to_vec(), *ends);
        f.tick(h);
        seen.push(f.current_name().unwrap_or_default().to_owned());
    }
    seen
}

const IN8: Leaf = Leaf::TargetLkpInRange { range: 8.0 };
const IN10: Leaf = Leaf::TargetLkpInRange { range: 10.0 };
const IN20: Leaf = Leaf::TargetLkpInRange { range: 20.0 };
const IN7: Leaf = Leaf::TargetLkpInRange { range: 7.0 };
const IN30: Leaf = Leaf::TargetLkpInRange { range: 30.0 };
const IN50: Leaf = Leaf::TargetLkpInRange { range: 50.0 };

/// Capture gf1's heavy, state by state, and its way back when the target walks off.
#[test]
fn the_heavy_walks_up_and_stands() {
    use Leaf::{CanSeeTarget, HasTarget, IsMuzzleClear, TargetSurprised};
    let mut h = Mock { ready: true, now: 10.0, ..Mock::default() };
    let (mut f, hd) = graph::build::<Mock>(Class::Heavy);
    graph::start(&mut f, &mut h);
    let steps: [(&[Leaf], Option<Kind>); 7] = [
        (&[], None),
        (&[HasTarget, CanSeeTarget, TargetSurprised], None),
        (&[HasTarget, CanSeeTarget], Some(Kind::Surprised)),
        (&[HasTarget, CanSeeTarget], None),
        (&[HasTarget, CanSeeTarget, IN8, IN10], None),
        (&[HasTarget, CanSeeTarget, IN8, IN10, IsMuzzleClear], None),
        (&[HasTarget, CanSeeTarget, IsMuzzleClear], None),
    ];
    let seen = walk(&mut f, &mut h, &steps);
    assert_eq!(seen, ["Patrol", "Surprised", "Suppress", "Suppress", "Suppress", "Shoot while still", "Suppress"]);
    assert_eq!(names(&f, "Shoot while still")[2..], ["OnNavmesh", "Has target", "Shoot while still"]);
    f.trigger(h.now, hd.death, None);
    assert_eq!(walk(&mut f, &mut h, &[(&[HasTarget], None)]), ["Dead"]);
}

/// It arrives where the target should be by now and finds nobody: it looks around, else for a spot to see it from.
#[test]
fn the_heavy_searches_where_it_arrives() {
    use Leaf::HasTarget;
    let arrive = |leaf: Option<Leaf>| {
        let mut h = Mock { ready: true, now: 10.0, ..Mock::default() };
        let (mut f, _) = graph::build::<Mock>(Class::Heavy);
        graph::start(&mut f, &mut h);
        let near: Vec<Leaf> = [HasTarget].into_iter().chain(leaf).collect();
        walk(&mut f, &mut h, &[(&[], None), (&[HasTarget], None), (&near, Some(Kind::Rush))]).pop()
    };
    assert_eq!(arrive(None).as_deref(), Some("MoveToPointWithLosOnTarget"));
    assert_eq!(arrive(Some(Leaf::TargetPredictedLkpInRange { range: 3.0 })).as_deref(), Some("SearchPastLKP"));
}

/// Out of its cover at the target, fight within 7 m; reloading, back into cover.
#[test]
fn the_shotgun_runs_up_and_fights() {
    use Leaf::{CanSeeTarget, HasTarget, IsReloading};
    let mut h = Mock { ready: true, now: 10.0, ..Mock::default() };
    let (mut f, _) = graph::build::<Mock>(Class::Shotgun);
    graph::start(&mut f, &mut h);
    let bark = Leaf::Bark(Voiceline::Reload);
    let steps: [(&[Leaf], Option<Kind>); 8] = [
        (&[], None),
        (&[HasTarget, CanSeeTarget, IN20, IN30, IN50], None),
        (&[HasTarget, IN20, IN30, IN50, IsReloading], Some(Kind::GoHide)),
        (&[HasTarget, CanSeeTarget, IN20, IN30, IN50], None),
        (&[HasTarget, CanSeeTarget, IN20, IN30, IN50], None),
        (&[HasTarget, CanSeeTarget, IN7, IN20, IN30, IN50], None),
        (&[HasTarget, CanSeeTarget, IN7, IN20, IN30, IN50, IsReloading], None),
        (&[HasTarget, CanSeeTarget, IN7, IN20, IN30, IN50, IsReloading, bark], None),
    ];
    let seen = walk(&mut f, &mut h, &steps);
    assert_eq!(seen, ["Patrol", "Go hide", "StayInCover", "Rush", "Rush", "DogFight", "DogFight", "Go hide"]);
    assert_eq!(names(&f, "Rush")[2..], ["OnNavmesh", "Has target", "Rush"]);
    assert_eq!(names(&f, "DogFight")[3..], ["Has target", "ReadyToChase", "DogFight"]);
}

#[test]
fn no_target_cycle() {
    let mut h = Mock::default();
    let (mut f, hd) = graph::build::<Mock>(Class::Plain);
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
