//! A shopkeeper from a save sleeps until NPCShopKeeper.DelayedSleepEnd, 3 s after its ServerInit; one spawned while the
//! server runs was never asleep.

use std::time::Duration;

use bevy_ecs::prelude::*;

use super::harness::Harness;
use super::npc_player_data::{KEEPER, harness, seen, spawn_npc, started};
use crate::determinism::start::install_start_invokes;
use crate::entity::invoke_handler::is_invoking;
use crate::entity::player::{flags, model_flags};
use crate::entity::{NetIndex, Networkable};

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

#[test]
fn a_spawned_keeper_never_sleeps() {
    let [(mut h, e), _] = live_and_loaded();
    assert_eq!(sent_asleep(h.sim.world(), e), (false, false));
    h.advance(Duration::from_secs(4));
    assert!(!woke(h.sim.world(), e));
}
