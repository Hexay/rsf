//! CritterAnimalFSM on a scripted host: npcw1's rabbit (WaitForNavMesh → Deactivate with no player
//! in 128 m, Dead on DeathTrans) and the wake-up path (Deactivate → Idle → Roam).

use rsf_ai::animal::critter::{self, CritterParams};
use rsf_ai::animal::critter_fsm::{self, ConnectionsEnv};
use rsf_ai::animal::{Kind, Leaf};
use rsf_ai::fsm::{Fsm, Host, Status};

#[derive(Default)]
struct Mock {
    now: f64,
    ready: bool,
    players: bool,
    idle_done: bool,
    player_checks: u32,
    entered: Vec<String>,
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
        let now = self.now as f32;
        match l {
            Leaf::IsNavmeshReady => self.ready,
            Leaf::NoPlayerConnectionsInRange(n) => n.evaluate(self, now, [0.0; 3]),
            _ => false,
        }
    }
    fn entered(&mut self, name: &str) {
        self.entered.push(name.into());
    }
}

impl ConnectionsEnv for Mock {
    fn has_close_connections(&mut self, _p: [f32; 3], radius: f32) -> bool {
        assert_eq!(radius, 128.0);
        self.player_checks += 1;
        self.players
    }
}

fn setup() -> (Fsm<Mock>, critter::CritterHandles, Mock) {
    let mut h = Mock::default();
    let (mut f, handles) = critter::build::<Mock>(&CritterParams::default());
    critter_fsm::init_no_players(&mut f, 0.0);
    critter::start(&mut f, &mut h);
    (f, handles, h)
}

#[test]
fn deactivates_without_players_and_dies() {
    let (mut f, handles, mut h) = setup();
    assert_eq!(f.current_name(), Some("WaitForNavMesh"));
    h.ready = true;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Deactivate"));
    for i in 1..40 {
        h.now = f64::from(i) * 0.5;
        f.tick(&mut h);
        assert_eq!(f.current_name(), Some("Deactivate"));
    }
    // the guard's own 5 s cache: one check per 5 s
    assert!((4..=5).contains(&h.player_checks), "{}", h.player_checks);
    h.now = 20.0;
    f.trigger(h.now, handles.death, Some(()));
    f.force_tick();
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Dead"));
}

#[test]
fn wakes_to_idle_then_roams() {
    let (mut f, _, mut h) = setup();
    h.ready = true;
    f.tick(&mut h);
    assert_eq!(f.current_name(), Some("Deactivate"));
    h.players = true;
    let mut t = 0.0;
    while f.current_name() == Some("Deactivate") && t < 10.0 {
        t += 0.5;
        h.now = t;
        f.tick(&mut h);
    }
    assert_eq!(f.current_name(), Some("PlayRandomAnimation"), "woken within the 5 s check");
    h.idle_done = true;
    h.now += 0.5;
    f.tick(&mut h);
    // the interest guard (host leaf, false here) is skipped for the unguarded roam
    assert_eq!(f.current_name(), Some("Roam"));
}
