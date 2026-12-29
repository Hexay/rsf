//! `PlayerBoat.Anchored`: a lowered anchor makes the boat 100 t heavy, stops its sails, engines and rudder and the
//! water's flow, and keeps it from drifting ashore for 6 h.
//! Read from the source; no vanilla run has lowered an anchor under a boat yet.

use bevy_ecs::prelude::*;

use super::Vehicle;
use crate::deployable::{anchor, ctx};
use crate::entity::networkable_port::NetChildren;

/// `rigidBody.mass` while anchored.
#[cfg(feature = "physx")]
pub const ANCHORED_MASS: f32 = 100_000.0;
/// `PlayerBoat.AnchoredDriftDelaySeconds` (server var, default).
const DRIFT_DELAY: f32 = 21_600.0;

/// `PlayerBoat.Anchored`
pub fn anchored(world: &World, boat: Entity) -> bool {
    world.get::<Vehicle>(boat).is_some_and(|v| v.boat_anchored)
}

/// port: PlayerBoat.OnAnchoredChanged
#[crate::probe::hit]
pub fn on_anchored_changed(world: &mut World, boat: Entity) {
    let holds = |&e: &Entity| ctx::is(world, e, anchor::CLASS) && ctx::has(world, e, anchor::LOWERED);
    let now = world.get::<NetChildren>(boat).is_some_and(|c| c.0.iter().any(holds));
    let time = crate::determinism::start::time(world);
    let real = crate::sim::real_time(world, time);
    let Some(mut v) = world.get_mut::<Vehicle>(boat) else { return };
    if v.boat_anchored != now {
        v.boat_anchored = now;
        v.drift_delayed_until = real + if now { DRIFT_DELAY } else { 0.0 };
    }
    #[cfg(feature = "physx")]
    crate::item_physics::physx::player_boat::anchored_changed(world, boat, now);
}

/// `PlayerBoat.PostServerLoad`'s `Init(loading: true)`: its `OnAnchoredChanged`.
/// TODO(exact): the rest of `PostServerLoad` (a dead boat's `Kill`, the boat put level at `Env.oceanlevel`).
pub fn post_server_load(world: &mut World, e: Entity) {
    if ctx::is(world, e, "PlayerBoat") {
        on_anchored_changed(world, e);
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "Anchored",
        read: |w, e| ctx::is(w, e, "PlayerBoat").then(|| anchored(w, e).into()),
        set: Some(|w, e, v| {
            let on = v.as_bool().ok_or_else(|| format!("not a bool: {v}"))?;
            w.get_mut::<Vehicle>(e).ok_or("no Vehicle")?.boat_anchored = on;
            Ok(())
        }),
    }
}

/// port: BaseBoat.DriftDelayed — at `Time.time` `time`.
#[crate::probe::hit]
pub fn drift_delayed(world: &World, boat: Entity, time: f32) -> bool {
    world.get::<Vehicle>(boat).is_some_and(|v| crate::sim::real_time(world, time) < v.drift_delayed_until)
}
