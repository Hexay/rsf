//! CritterAnimalFSM / SwimmingNPCFSM / BasicAnimalFsm members on scripted envs.

use rsf_ai::animal::basic_hooks::{boar_categorize, set_combat_movement};
use rsf_ai::animal::chase::MoveToTarget;
use rsf_ai::animal::critter_fsm::{ConnectionsEnv, IdleState, NoPlayerConnections, StopIdle, critter_idle, frog_agent, frog_idle};
use rsf_ai::animal::swimming_fsm::{RoamWater, SwimFsmEnv, SwimToPoint, get_away_from_shore};
use rsf_ai::animal::water::SwimEnv;
use rsf_ai::fsm::Status;
use rsf_ai::math::V3;

struct Conn {
    close: bool,
    checks: u32,
}

impl ConnectionsEnv for Conn {
    fn has_close_connections(&mut self, _p: V3, radius: f32) -> bool {
        assert_eq!(radius, 128.0);
        self.checks += 1;
        self.close
    }
}

#[test]
fn no_player_connections_checks_at_init_then_every_timeout() {
    let mut env = Conn { close: false, checks: 0 };
    let mut t = NoPlayerConnections::new(10.0);
    t.init(0.0);
    assert!(t.evaluate(&mut env, 0.0, [0.0; 3]));
    env.close = true;
    assert!(t.evaluate(&mut env, 9.9, [0.0; 3]), "cached until the timeout");
    assert!(!t.evaluate(&mut env, 10.0, [0.0; 3]));
    assert_eq!(env.checks, 2);
}

#[test]
fn stop_idle_succeeds_when_its_timer_runs_out() {
    let s = StopIdle { idle_end_time: rsf_ai::timer::TimeUntil(5.0), ..StopIdle::default() };
    assert_eq!(s.update(4.0), Status::NONE);
    assert_eq!(s.update(5.0), Status::SUCCESS);
    assert_eq!(critter_idle(), IdleState::RandomIdle);
    assert_eq!(frog_idle(), IdleState::StopIdle);
    let mut cache = None;
    assert_eq!(frog_agent(&mut cache, || 7u32), 7);
    assert_eq!(frog_agent(&mut cache, || 9u32), 7);
}

#[test]
fn combat_movement_and_boar() {
    let mut m = MoveToTarget::default();
    set_combat_movement(&mut m, 4, 2.5);
    assert_eq!((m.gait, m.stop_at_destination, m.stopping_distance, m.succeed_at_destination), (4, false, 2.5, false));
    assert_eq!(boar_categorize(), "Boar");
}

#[derive(Default)]
struct Sea {
    pos: V3,
    dest: V3,
    depth: f32,
    shore: Option<(V3, f32)>,
    draws: Vec<(f32, f32)>,
}

impl SwimEnv for Sea {
    fn set_flag_networked(&mut self, _flag: u32, _value: bool) {}
    fn overall_water_depth(&mut self, _p: V3) -> f32 {
        self.depth
    }
}

impl SwimFsmEnv for Sea {
    fn time(&mut self) -> f32 {
        0.0
    }
    fn position(&mut self) -> V3 {
        self.pos
    }
    fn destination(&mut self) -> V3 {
        self.dest
    }
    fn set_destination(&mut self, p: V3) {
        self.dest = p;
    }
    fn water_clamp(&mut self, p: V3) -> V3 {
        p
    }
    fn draw_range(&mut self, _site: &'static str, min: f32, max: f32) -> f32 {
        self.draws.push((min, max));
        0.0
    }
    fn inside_unit_circle(&mut self, _site: &'static str) -> [f32; 2] {
        [0.0, 0.5]
    }
    fn water_and_terrain_surface(&mut self, _p: V3) -> (f32, f32) {
        (0.0, -10.0)
    }
    fn coarse_vector_to_shore(&mut self, _p: V3) -> Option<(V3, f32)> {
        self.shore
    }
}

#[test]
fn roam_water_picks_a_leg_at_target_depth() {
    let mut env = Sea { depth: 10.0, ..Sea::default() };
    let mut r = RoamWater::default();
    assert_eq!(r.enter(&mut env), Status::NONE);
    assert_eq!((env.dest[0], env.dest[2]), (0.0, 10.0), "first leg: 10 m along the unit-circle draw");
    assert!((env.dest[1] + 3.0).abs() < 1e-5, "30% down the 10 m column");
    assert_eq!(env.draws, vec![(-1.5, 1.5)]);
    assert_eq!(r.update(&mut env), Status::NONE);
    env.pos = [0.0, -3.0, 8.0];
    assert_eq!(r.update(&mut env), Status::SUCCESS);
    r.exit(&mut env);
    assert_eq!(env.dest, env.pos);
}

#[test]
fn roam_water_gives_up_in_shallows() {
    let mut env = Sea { depth: 1.0, shore: Some(([1.0, 0.0, 0.0], 5.0)), ..Sea::default() };
    let mut r = RoamWater::default();
    assert_eq!(r.enter(&mut env), Status::SUCCESS, "no deep leg: the state ends");
    assert_eq!(env.draws.len(), 3, "attempts after the first turn off the shore by +-45");
    assert_eq!(get_away_from_shore(&mut env, [0.0; 3]), Some([-1.0, 0.0, 0.0]));
}
