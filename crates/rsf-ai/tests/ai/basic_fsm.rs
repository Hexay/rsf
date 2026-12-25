//! BasicAnimalFsm on a scripted host: the decompile's tick/transition semantics (docs/server/AI.md).

use rsf_ai::animal::basic::{self, BasicParams};
use rsf_ai::animal::{Kind, Leaf};
use rsf_ai::fsm::{Fsm, Host, Status};
use rsf_ai::rng::UnityRandom;

#[derive(Default)]
struct Mock {
    now: f64,
    rng: UnityRandom,
    ready: bool,
    target: bool,
    close: bool,
    fast: bool,
    roam_done: bool,
    draws: Vec<&'static str>,
    entered: Vec<String>,
}

impl Host for Mock {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = ();

    fn now(&self) -> f64 {
        self.now
    }
    fn value(&mut self, site: &'static str) -> f32 {
        self.draws.push(site);
        self.rng.value()
    }
    fn should_refresh_fast(&mut self) -> bool {
        self.fast
    }
    fn enter(&mut self, _n: &str, _s: &mut Kind, _p: &()) -> Status {
        Status::NONE
    }
    fn update(&mut self, _n: &str, s: &mut Kind, _dt: f32) -> Status {
        match s {
            Kind::Roam | Kind::Idle | Kind::Sleep if self.roam_done => Status::SUCCESS,
            _ => Status::NONE,
        }
    }
    fn exit(&mut self, _n: &str, _s: &mut Kind) {}
    fn eval(&mut self, l: &mut Leaf, _p: &mut ()) -> bool {
        match l {
            Leaf::IsNavmeshReady => self.ready,
            Leaf::HasTarget => self.target,
            Leaf::CanReachTarget => true,
            Leaf::TargetInRange { .. } | Leaf::HasStraightPathToTarget => self.close,
            _ => false,
        }
    }
    fn entered(&mut self, name: &str) {
        self.entered.push(name.into());
    }
}

fn setup() -> (Fsm<Mock>, Mock) {
    let mut h = Mock { rng: UnityRandom { s: [1, 2, 3, 4] }, ..Default::default() };
    let (mut f, _) = basic::build::<Mock>(&BasicParams::default());
    basic::start(&mut f, &mut h);
    (f, h)
}

#[test]
fn waits_for_navmesh_then_roams() {
    let (mut f, mut h) = setup();
    assert_eq!(f.current_name(), Some("WaitForNavmesh"));
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("WaitForNavmesh"));
    h.ready = true;
    h.now = 0.4;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("WaitForNavmesh"), "0.5 s refresh");
    h.now = 0.5;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Roam"));
    // Roam's RandomChance (sleep) draws on entry, as do no other guards on its ancestry
    assert_eq!(h.draws, vec!["Rust.Ai.Gen2.Trans_RandomChance.OnStateEnter"]);
}

#[test]
fn roam_end_picks_idle_and_redraws_on_return() {
    let (mut f, mut h) = setup();
    h.ready = true;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Roam"));
    h.roam_done = true;
    h.now = 0.5;
    f.tick(&mut h);
    // End transition → Idle (or Sleep) forces a tick; Idle's own end goes straight back to Roam
    // only on its next update.
    let n = f.current_name().map(str::to_owned);
    assert!(matches!(n.as_deref(), Some("Idle" | "Sleep")), "{n:?}");
    assert_eq!(f.next_refresh, 0.0);
    h.now = 0.53;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Roam"));
    assert_eq!(h.draws.len(), 2);
}

/// ai8-hunt-mt's bear 26160: the window opens on its Attack; vanilla's next one is its interval later.
#[test]
fn a_restored_attack_spends_the_attack_interval() {
    let next = |spend: bool| {
        let mut h = Mock { target: true, close: true, ready: true, ..Default::default() };
        let (mut f, _) = basic::build::<Mock>(&BasicParams { attack_interval: 3.0, ..Default::default() });
        let (Some(chase), Some(attack)) = (f.find("Chase"), f.find("Attack")) else { panic!("states of the basic graph") };
        h.now = 10.0;
        f.set_state(&mut h, attack, (), None);
        if spend {
            f.spend_cooldowns(&[(chase, 8.0), (attack, 10.0), (attack, 10.0)]);
        }
        h.now = 11.0;
        f.set_state(&mut h, chase, (), None);
        while f.current == Some(chase) {
            h.now += 0.25;
            f.next_refresh = 0.0;
            f.tick(&mut h);
        }
        h.now
    };
    assert_eq!((next(false), next(true)), (11.25, 13.0));
}

#[test]
fn target_starts_chase_and_loss_cools_down() {
    let (mut f, mut h) = setup();
    h.ready = true;
    f.tick(&mut h);
    h.target = true;
    h.now = 0.5;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Chase"));
    h.target = false;
    h.now = 1.0;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Cooldown"));
    h.now = 6.0;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Roam"));
    assert_eq!(h.entered, ["WaitForNavmesh", "Roam", "Chase", "Cooldown", "Roam"]);
}
