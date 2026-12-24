//! Breadth-pass ports (life cycle, loads, garage) on decompile cases, without truth.

use rsf_io::env::NoEnv;
use rsf_io::garage::{self, Garage, GarageEnv, LiftAnim, LiftState, Occupant, OccupantLock};
use rsf_io::graph::{BUSY, Io, ON};
use rsf_io::kind::Kind;
use rsf_io::loads::{IoConn, IoMsg};
use serde_json::Map;

fn io_with(ty: &str) -> Io {
    let mut io = Io::default();
    let mut n = rsf_io::prefab::node_of_prefab(1, ty, &Map::new()).unwrap_or_else(|| panic!("{ty}"));
    n.outputs.push(n.outputs.first().cloned().unwrap_or(rsf_io::graph::Slot {
        connected: None,
        connected_to_slot: 0,
        ty: rsf_io::graph::IoType::Electric,
        main_power_slot: false,
        root_connections_only: false,
        handle: [0.0; 3],
    }));
    io.nodes.insert(1, n);
    io
}

#[test]
fn switch_server_init_clears_busy_with_an_update() {
    let mut io = io_with("ElectricSwitch");
    io.m(1).set(BUSY, true);
    rsf_io::life::switch_server_init(&mut io, 1);
    assert!(!io.n(1).has(BUSY));
    assert_eq!(io.sends.len(), 1);
}

#[test]
fn timer_post_server_load() {
    let mut io = io_with("TimerSwitch");
    io.m(1).set(ON, true);
    rsf_io::life::timer_post_server_load(&mut io, 1);
    assert!(!io.n(1).has(ON), "an idle timer saved On is switched off");
}

#[test]
fn io_entity_load_clears_lineless_outputs() {
    let mut io = io_with("ElectricSwitch");
    io.m(1).outputs[0].connected = Some(9);
    let conn = |id, lines| IoConn { connected_id: id, connected_to_slot: 2, ty: 0, has_line_points: lines };
    let msg = IoMsg { outputs: Some(vec![conn(5, false), conn(6, true), conn(7, true)]), ..Default::default() };
    rsf_io::loads::io_entity_load(&mut io, &mut NoEnv, 1, Some(&msg), true);
    let o = &io.n(1).outputs;
    assert_eq!(o.len(), 3);
    assert_eq!((o[0].connected, o[1].connected, o[2].connected_to_slot), (Some(5), Some(6), 2));
    let timer = IoMsg { generic_float1: 3.5, generic_float2: 20.0, ..Default::default() };
    let mut io = io_with("TimerSwitch");
    rsf_io::loads::timer_load(&mut io, 1, Some(&timer));
    assert!(matches!(&io.n(1).kind, Kind::Timer(t) if t.time_passed == 3.5 && t.timer_length == 20.0));
}

#[derive(Default)]
struct Car {
    loot_refreshes: i32,
    plays: Vec<(f32, Option<f32>)>,
}

impl GarageEnv for Car {
    fn trigger_car(&mut self, _id: u64) -> Option<u64> {
        Some(50)
    }
    fn car_is_fully_spawned(&mut self, _car: u64) -> bool {
        true
    }
    fn car_set_mode(&mut self, _car: u64, _e: bool, _i: bool) {}
    fn car_lift_sqr_distance(&mut self, _id: u64, _car: u64) -> f32 {
        0.25
    }
    fn car_could_be_edited(&mut self, _car: u64) -> bool {
        true
    }
    fn car_is_complete(&mut self, _car: u64) -> bool {
        false
    }
    fn car_speed(&mut self, _car: u64) -> f32 {
        0.0
    }
    fn car_is_kinematic(&mut self, _car: u64) -> bool {
        false
    }
    fn car_has_any_modules(&mut self, _car: u64) -> bool {
        false
    }
    fn car_lock(&mut self, _car: u64) -> (bool, bool) {
        (true, false)
    }
    fn car_remove_lock(&mut self, _car: u64) {}
    fn car_physics(&mut self, _car: u64, _enabled: bool) {}
    fn magnet_snap(&mut self, _id: u64, _car: u64) {}
    fn player_trigger_has_any_contents(&mut self, _id: u64) -> bool {
        false
    }
    fn refresh_loot(&mut self, _id: u64) -> bool {
        self.loot_refreshes += 1;
        false
    }
    fn wake_rigidbodies(&mut self, _id: u64, _radius: f32, _mask: i32) {}
    fn lift_anim(&mut self, _id: u64) -> Option<LiftAnim> {
        Some(LiftAnim { length: 2.0, is_playing: false, lift_pos: [0.0, 1.0, 0.0], down_pos: [0.0; 3] })
    }
    fn lift_anim_play(&mut self, _id: u64, speed: f32, time: Option<f32>) {
        self.plays.push((speed, time));
    }
    fn lift_anim_snap(&mut self, _id: u64, time: f32) {
        self.plays.push((f32::NAN, Some(time)));
    }
}

#[test]
fn garage_raises_the_lift_for_an_editable_incomplete_car() {
    let mut io = io_with("ModularCarGarage");
    let (mut env, mut g) = (Car::default(), Garage { has_player_trigger: true, ..Default::default() });
    garage::server_init(&mut io, &mut env, 1, &mut g);
    assert_eq!(g.vehicle_lift_state, LiftState::Down);
    garage::fixed_update(&mut io, &mut env, 1, &mut g);
    assert!(g.platform_is_occupied && g.has_editable_occupant && !g.has_driveable_occupant);
    assert_eq!(g.occupant_lock_state, OccupantLock::NoLock);
    assert_eq!(g.vehicle_lift_state, LiftState::Up, "editable and not driveable: up");
    assert_eq!(env.loot_refreshes, 1, "EditableOccupantEntered");
    assert!(io.is_invoking(1, garage::MOVE_LIFT_UP));
    garage::set_occupant_state(&mut io, &mut env, 1, &mut g, Occupant::NONE, false);
    assert_eq!(g.vehicle_lift_state, LiftState::Down);
    garage::move_lift_down(&mut env, 1, 4.0);
    assert_eq!(env.plays.last(), Some(&(-0.5, Some(1.0))), "a stopped lift 1 m up restarts from the top");
}
