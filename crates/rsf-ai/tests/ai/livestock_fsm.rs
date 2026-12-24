//! LivestockAnimalFSM's graph on a scripted host (InitShared's wiring), and its pure members.

use rsf_ai::fsm::{Fsm, Host, Status};
use rsf_ai::livestock_fsm::graph::{self, Kind, Leaf, TransitionFields};
use rsf_ai::livestock_fsm::profiler::{Profiler, Section};
use rsf_ai::livestock_fsm::states::Rest;
use rsf_ai::livestock_fsm::{Handles, wants_to_be_alone};

#[derive(Default)]
struct Mock {
    now: f64,
    ready: bool,
    night: bool,
    idle_done: bool,
}

impl Host for Mock {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = ();

    fn now(&self) -> f64 {
        self.now
    }
    fn value(&mut self, _site: &'static str) -> f32 {
        0.5
    }
    fn should_refresh_fast(&mut self) -> bool {
        false
    }
    fn enter(&mut self, _n: &str, _s: &mut Kind, _p: &()) -> Status {
        Status::NONE
    }
    fn update(&mut self, _n: &str, s: &mut Kind, _dt: f32) -> Status {
        match s {
            Kind::RandomIdle if self.idle_done => Status::SUCCESS,
            _ => Status::NONE,
        }
    }
    fn exit(&mut self, _n: &str, _s: &mut Kind) {}
    fn eval(&mut self, l: &mut Leaf, _p: &mut ()) -> bool {
        match l {
            Leaf::IsNavmeshReady => self.ready,
            Leaf::WantsSleep(_) => self.night,
            Leaf::IsFollowingPlayer => false,
            _ => false,
        }
    }
}

fn setup(patrol: bool) -> (Fsm<Mock>, Handles, Mock) {
    let mut h = Mock::default();
    let (mut f, handles) = graph::build::<Mock>(patrol, TransitionFields::default());
    f.set_state(&mut h, handles.wait, (), None);
    f.set_active(true);
    (f, handles, h)
}

#[test]
fn waits_for_navmesh_then_idles_and_dies() {
    let (mut f, handles, mut h) = setup(false);
    assert_eq!(f.current_name(), Some("WaitForNavMesh"));
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("WaitForNavMesh"));
    h.ready = true;
    h.now = 1.0;
    f.tick(&mut h);
    assert_eq!(f.current, Some(handles.random_idle));
    f.trigger(h.now, handles.death_trans, Some(()));
    h.now = 2.0;
    f.tick(&mut h);
    assert_eq!(f.current, Some(handles.dead));
}

#[test]
fn idle_end_goes_to_sleep_at_night_and_loops_by_day() {
    let (mut f, handles, mut h) = setup(false);
    h.ready = true;
    f.tick(&mut h);
    assert_eq!(f.current, Some(handles.random_idle));
    h.idle_done = true;
    h.now = 1.0;
    f.tick(&mut h);
    assert_eq!(f.current, Some(handles.random_idle), "by day the end transition loops to idle");
    h.night = true;
    h.now = 2.0;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Sleep"));
}

#[test]
fn patrol_prefabs_skip_the_herd_graph() {
    let (f, handles, _) = setup(true);
    let not_hurt = f.find("Not hurt").map(|s| f.states[s.0 as usize].parent);
    assert_eq!(not_hurt, Some(None), "Not hurt is never attached");
    let patrol = f.find("Patrol_Points").and_then(|s| f.states[s.0 as usize].parent);
    assert_eq!(patrol, f.find("Alive"));
    assert_eq!(f.states[handles.wait.0 as usize].transitions.len(), 1);
}

#[test]
fn herd_graph_nests_as_vanilla() {
    let (f, handles, _) = setup(false);
    let parent = |s: rsf_ai::fsm::StateId| f.states[s.0 as usize].parent.map(|p| f.states[p.0 as usize].name.clone());
    assert_eq!(parent(handles.random_idle).as_deref(), Some("Can follow"));
    assert_eq!(parent(handles.wait).as_deref(), Some("Not hurt"));
    assert_eq!(parent(handles.get_up).as_deref(), Some("Alive"));
    assert_eq!(parent(handles.seek_mate).as_deref(), Some("Not engaged"));
    assert_eq!(parent(handles.mount_vehicle).as_deref(), Some("Alive"));
    assert_eq!(f.states[handles.random_idle.0 as usize].end.len(), 9);
}

#[test]
fn wants_to_be_alone_only_while_courting() {
    let (_, handles, _) = setup(false);
    assert!(wants_to_be_alone(Some(handles.frolic), &handles));
    assert!(wants_to_be_alone(Some(handles.mate), &handles));
    assert!(!wants_to_be_alone(Some(handles.random_idle), &handles));
    assert!(!wants_to_be_alone(None, &handles));
}

#[test]
fn rest_since_stood_up_is_max_until_first_exit() {
    let r = Rest::default();
    assert_eq!(r.since_stood_up(10.0), f32::MAX);
    let r = Rest { has_stood_up: true, stood_up: rsf_ai::timer::TimeSince(4.0), ..Rest::default() };
    assert_eq!(r.since_stood_up(10.0), 6.0);
}

#[test]
fn profiler_records_only_when_enabled() {
    let mut p = Profiler { frequency: 1_000_000, ..Profiler::default() };
    let s = p.sample(Section::Fsm, 100);
    p.dispose(s, 300, 7);
    assert_eq!(p.calls_measured(Section::Fsm), 0);
    p.enabled = true;
    let s = p.sample(Section::Fsm, 100);
    p.dispose(s, 300, 7);
    let s = p.sample(Section::Fsm, 400);
    p.dispose(s, 500, 9);
    assert_eq!(p.calls_measured(Section::Fsm), 2);
    assert_eq!(p.frames_measured(), 3);
    assert_eq!(p.total_microseconds(Section::Fsm), 300.0);
    assert_eq!(p.microseconds_per_call(Section::Fsm), 150.0);
    assert_eq!(p.microseconds_per_frame(Section::Needs), 0.0);
    p.reset();
    assert_eq!(p.frames_measured(), 0);
}
