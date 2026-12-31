//! A shopkeeper from a save sleeps until NPCShopKeeper.DelayedSleepEnd, 3 s after its ServerInit; one spawned while the
//! server runs was never asleep.

use std::sync::Arc;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_physics::{PhysicsWorld, Terrain};

use super::harness::{Harness, SIZE};
use super::npc_player_data::{KEEPER, harness, seen, spawn_npc, started, started_on};
use crate::determinism::start::install_start_invokes;
use crate::entity::invoke_handler::is_invoking;
use crate::entity::player::{flags, model_flags};
use crate::entity::{NetIndex, Networkable, Transform};
use crate::physics::Physics;

/// Its flag and its model state's, as sent.
fn sent_asleep(w: &World, e: Entity) -> (bool, bool) {
    let bp = seen(w, e, 0.0).base_player.unwrap();
    (bp.player_flags & flags::SLEEPING != 0, bp.model_state.unwrap().flags & model_flags::SLEEPING != 0)
}

/// EndSleeping alone queues it, after its draw.
fn woke(w: &World, e: Entity) -> bool {
    is_invoking(w, e, "BasePlayer.UpdateClanLastSeen")
}

/// A keeper spawned in a running server, and the server booted from that one's save.
fn live_and_loaded() -> [(Harness, Entity); 2] {
    let mut live = harness();
    let w = live.sim.world_mut();
    install_start_invokes(w);
    let keeper = spawn_npc(w, KEEPER);
    let id = w.get::<Networkable>(keeper).unwrap().id;
    let mut loaded = started(Some(super::persist_aboard::saved(w)));
    install_start_invokes(loaded.sim.world_mut());
    let e = loaded.sim.world().resource::<NetIndex>().0[&id];
    [(live, keeper), (loaded, e)]
}

#[test]
fn a_loaded_keeper_is_sent_asleep() {
    let [_, (h, e)] = live_and_loaded();
    assert_eq!(sent_asleep(h.sim.world(), e), (true, true));
}

#[test]
fn a_loaded_keeper_wakes_after_3_s() {
    let [_, (mut h, e)] = live_and_loaded();
    h.advance(Duration::from_secs(2));
    assert!(!woke(h.sim.world(), e));
    h.advance(Duration::from_secs(2));
    assert!(woke(h.sim.world(), e));
    assert_eq!(sent_asleep(h.sim.world(), e), (false, false));
}

/// Flat ground 5 m up, where the keeper stands.
fn flat_ground() -> Physics {
    const RES: usize = 65;
    let heights = vec![(505.0f32 / 1000.0 * 32766.0).round() as i16; RES * RES];
    Physics { world: Arc::new(PhysicsWorld::new(Terrain::new(SIZE, heights.clone(), &heights), Vec::new())), ..Physics::empty() }
}

/// The server booted from a keeper's save, it saved `up` m over the ground.
fn loaded_over_ground(up: f32) -> (Harness, Entity) {
    let mut live = harness();
    let w = live.sim.world_mut();
    let keeper = spawn_npc(w, KEEPER);
    let id = w.get::<Networkable>(keeper).unwrap().id;
    let mut sav = super::persist_aboard::saved(w);
    let r = sav.entities.iter_mut().find(|r| super::persist_aboard::uid(r) == id.0).unwrap();
    r.base_entity.as_deref_mut().unwrap().pos.y += up;
    let h = started_on(Some(sav), flat_ground());
    let e = h.sim.world().resource::<NetIndex>().0[&id];
    (h, e)
}

fn falling(w: &World, e: Entity) -> bool {
    seen(w, e, 0.0).base_player.unwrap().player_flags & flags::SERVER_FALL != 0
}

fn height(w: &World, e: Entity) -> f32 {
    w.get::<Transform>(e).unwrap().position.y
}

#[test]
fn a_loaded_keeper_in_the_air_falls_to_the_ground() {
    let (mut h, e) = loaded_over_ground(6.0);
    let from = height(h.sim.world(), e);
    assert!(falling(h.sim.world(), e) && from > 10.0, "StartSleeping: SetServerFall(true)");
    let mut at = from;
    for _ in 0..20 {
        h.advance(Duration::from_millis(100));
        let y = height(h.sim.world(), e);
        assert!(y <= at, "{y} after {at}");
        at = y;
    }
    assert!(!falling(h.sim.world(), e), "landed: SetServerFall(false)");
    assert!((at - 5.0).abs() < 0.1, "on the ground: {at}");
}

#[test]
fn a_loaded_keeper_on_the_ground_lands_at_once() {
    let (h, e) = loaded_over_ground(0.0);
    assert!(!falling(h.sim.world(), e));
    assert!((height(h.sim.world(), e) - 5.0).abs() < 0.1);
}

#[test]
fn waking_ends_the_fall() {
    let (mut h, e) = loaded_over_ground(300.0);
    install_start_invokes(h.sim.world_mut());
    let mut wait = |n| (0..n).for_each(|_| drop(h.advance(Duration::from_millis(100))));
    wait(20);
    assert!(falling(h.sim.world(), e));
    let mut wait = |n| (0..n).for_each(|_| drop(h.advance(Duration::from_millis(100))));
    wait(20);
    let w = h.sim.world();
    assert!(!falling(w, e) && height(w, e) > 50.0, "EndSleeping: SetServerFall(false) at {}", height(w, e));
}

#[test]
fn a_spawned_keeper_never_sleeps() {
    let [(mut h, e), _] = live_and_loaded();
    assert_eq!(sent_asleep(h.sim.world(), e), (false, false));
    h.advance(Duration::from_secs(4));
    assert!(!woke(h.sim.world(), e));
}
