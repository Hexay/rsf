use bevy_ecs::prelude::*;
use rsf_server::entity::invoke_fixed::{InvokeHandlerFixedTime, invoke_repeating_fixed_time};
use rsf_server::entity::invoke_handler::InvokeHandler;
use rsf_server::entity::position_net::{body_written, network_position_tick, ticks_since_stopped};
use rsf_server::entity::{NetId, Networkable, Transform};
use rsf_server::item_physics::net_position::*;
use rsf_server::math::Vec3;
use rsf_server::sim::SimTime;

const NPT: &str = "BaseEntity.NetworkPositionTick";

#[test]
fn six_ticks_follow_the_last_change() {
    let mut t = PositionTick { next: 0.0, stopped: 0, changed: true, rate: RATE, fixed_time: true, group: true };
    assert!(tick(&mut t));
    let sent = (0..10).filter(|_| tick(&mut t)).count();
    assert_eq!(sent, 6);
    t.changed = true;
    assert!(tick(&mut t));
    assert_eq!(t.stopped, 0);
}

/// det-critters f164: the free clock ran the bikes' and cars' ticks too, so their group updates came a frame early.
#[test]
fn a_fixed_time_ticker_runs_on_its_handler_only() {
    let mut w = World::new();
    w.insert_resource(rsf_server::ServerConfig::from_args(["+rsf.map", "m.map", "+rsf.lockstep", "0.03125"].map(String::from)).unwrap());
    w.insert_resource(SimTime { now: std::time::Duration::from_secs(5), ..Default::default() });
    w.init_resource::<InvokeHandler>();
    w.init_resource::<InvokeHandlerFixedTime>();
    let due = PositionTick { next: 0.0, stopped: 6, changed: false, rate: RATE, fixed_time: true, group: true };
    let e = w.spawn((Networkable { id: NetId(1), prefab_id: 1, group: None, creation_frame: 0 }, due)).id();
    invoke_repeating_fixed_time(&mut w, e, NPT);
    run(&mut w);
    assert_eq!(w.get::<PositionTick>(e), Some(&due));
}

/// det-critters f164: the horses, sidecars and the trike are awake, though ours never moves them.
#[test]
fn an_awake_unsimulated_body_counts_as_changed() {
    let mut w = World::new();
    w.insert_resource(SimTime::default());
    w.init_resource::<InvokeHandler>();
    let e = w.spawn(Transform { position: Vec3::new(1.0, 2.0, 3.0), rotation: Vec3::new(0.0, 0.0, 0.0) }).id();
    network_position_tick(&mut w, e);
    network_position_tick(&mut w, e);
    assert_eq!(ticks_since_stopped(&w, e), Some(1));
    body_written(&mut w, e);
    network_position_tick(&mut w, e);
    assert_eq!(ticks_since_stopped(&w, e), Some(0));
    network_position_tick(&mut w, e);
    assert_eq!(ticks_since_stopped(&w, e), Some(1));
}
