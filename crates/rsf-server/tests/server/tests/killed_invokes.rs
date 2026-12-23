//! `InvokeHandler.DoTick` over the invokes of a killed entity (`invoke_tick::destroy_object`).

use bevy_ecs::prelude::*;

use super::harness::Harness;
use crate::entity::invoke_handler::{InvokeHandler, Key, invoke_randomized};
use crate::entity::invoke_lockstep::kill::KILL_MESSAGE;
use crate::entity::invoke_tick::{begin_invokes, late_update_handlers};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::npc::brain::TICK_MOVEMENT;
use crate::npc::poses::NPT;

const MOVE: &str = "NPCPlayer.TickMovement";

/// An entity whose repeats are all due on the next frame, listed after its KillMessage when `kill_first`.
fn world(kill_first: Option<bool>) -> (Harness, Entity) {
    let mut h = Harness::new();
    let w = h.sim.world_mut();
    w.insert_resource(InvokeHandler::default());
    let id = NetId(900_000);
    let e = w.spawn(Networkable { id, prefab_id: 0, group: None, creation_frame: 0 }).id();
    w.resource_mut::<NetIndex>().0.insert(id, e);
    let kill = |w: &mut World| invoke_randomized(w, e, KILL_MESSAGE, 0.0, -1.0, 0.0);
    if kill_first == Some(true) {
        kill(w);
    }
    for method in [MOVE, TICK_MOVEMENT, NPT] {
        invoke_randomized(w, e, method, 0.0, 0.1, 0.01);
    }
    if kill_first == Some(false) {
        kill(w);
    }
    (h, e)
}

fn frame(h: &mut Harness) {
    let w = h.sim.world_mut();
    begin_invokes(w);
    late_update_handlers(w);
}

/// How long until `e`'s listed `method` is due.
fn due_in(h: &Harness, e: Entity, method: &'static str) -> Option<f32> {
    let w = h.sim.world();
    let now = crate::determinism::start::time(w);
    w.resource::<InvokeHandler>().listed_all().find(|(a, _)| a.key == Key::named(e, method)).map(|(_, due)| due - now)
}

fn jittered(due: Option<f32>) -> bool {
    due.is_some_and(|d| (0.0899..=0.1101).contains(&d) && d != 0.1)
}

#[test]
fn an_entity_killed_by_an_invoke_still_draws_for_its_later_ones() {
    let (mut h, e) = world(Some(true));
    frame(&mut h);
    assert!(h.sim.world().get_entity(e).is_err());
    assert!(jittered(due_in(&h, e, MOVE)), "{:?}", due_in(&h, e, MOVE));
    assert!(jittered(due_in(&h, e, TICK_MOVEMENT)), "{:?}", due_in(&h, e, TICK_MOVEMENT));
    assert_eq!(due_in(&h, e, NPT), None, "DoServerDestroy cancels it");
    frame(&mut h);
    assert_eq!((due_in(&h, e, MOVE), due_in(&h, e, TICK_MOVEMENT)), (None, None));
}

#[test]
fn an_entity_killed_before_the_invokes_draws_nothing() {
    let (mut h, e) = world(None);
    // listed, not run: the adds of a frame whose DoTick is over
    crate::entity::invoke_handler::apply_adds_now(h.sim.world_mut());
    crate::entity::kill::kill(h.sim.world_mut(), e);
    frame(&mut h);
    assert_eq!([MOVE, TICK_MOVEMENT, NPT].map(|m| due_in(&h, e, m)), [None; 3]);
}

#[test]
fn a_row_before_the_kill_ran_on_the_live_entity() {
    let (mut h, e) = world(Some(false));
    frame(&mut h);
    assert!(h.sim.world().get_entity(e).is_err());
    assert!(jittered(due_in(&h, e, MOVE)));
    assert_eq!(due_in(&h, e, NPT), None);
}
