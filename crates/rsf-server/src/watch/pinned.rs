//! Ours-only watch field `rsf.pinned`: which replay pins drive the entity (empty = ours' own sim).
//! Vanilla never records it, so it is shown (`--series`) but never diffed.

use bevy_ecs::prelude::{Entity, World};

use crate::entity::Networkable;
use crate::probe::V;

/// `puppet` (animal/NPC poses, `animal::puppet`), `track` (recorded rigid-body poses),
/// `updates` / `stationary` (a vehicle's recorded UpdateClients / Reserved7).
pub fn families(world: &World, e: Entity) -> Vec<&'static str> {
    let mut out = Vec::new();
    if world.get::<Networkable>(e).is_some_and(|n| crate::animal::puppet::is_puppet(world, n.id.0)) {
        out.push("puppet");
    }
    if world.get::<crate::item_physics::track::Track>(e).is_some() {
        out.push("track");
    }
    if world.get::<crate::vehicle::track_pins::UpdatePins>(e).is_some() {
        out.push("updates");
    }
    if world.get::<crate::vehicle::track_pins::StationaryPins>(e).is_some() {
        out.push("stationary");
    }
    out
}

#[cfg(test)]
#[test]
fn names_each_pin_family_on_the_entity() {
    let mut w = World::new();
    let (own, pinned) = (w.spawn_empty().id(), w.spawn(crate::vehicle::track_pins::UpdatePins::default()).id());
    assert!(families(&w, own).is_empty());
    assert_eq!(families(&w, pinned), ["updates"]);
    let f = crate::probe::inventory::iter::<super::Field>().find(|f| f.path == "rsf.pinned").expect("registered");
    assert!(matches!((f.read)(&w, pinned), Some(V::Str(s)) if s == "updates"));
}

crate::probe::inventory::submit! {
    super::Field { path: "rsf.pinned", read: |w, e| Some(V::Str(families(w, e).join(","))), set: None }
}
