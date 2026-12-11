//! `HotAirBalloon.balloonColliders`: the envelope's MeshColliders, active in the prefab, which
//! FixedUpdate keeps active only while the body is awake or inflated (docs/physics/SEMANTICS.md
//! § Runtime collider toggles).

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part};
use rsf_vehicle::Kind;

use super::engine::Engine;
use crate::entity::{Networkable, field_parts};

/// port: HotAirBalloon.FixedUpdate's `balloonColliders` loop — active iff
/// `!myRigidbody.IsSleeping() || inflationLevel > 0`; a flip rebuilds `e`'s colliders.
#[crate::probe::hit]
pub fn fixed_update(world: &mut World, e: Entity) {
    let Some(b) = world.get::<Engine>(e).filter(|en| en.0.kind == Kind::Balloon).map(|en| en.0.balloon) else { return };
    // TODO(exact): an unknown sleep (no tap, pins or model) is taken as asleep; PhysX's sleep entry
    // (energy test, wake counter) isn't modelled, so ours drops the envelope from the first step.
    let awake = super::track_pins::rigidbody_sleeping(world, e).is_some_and(|s| !s);
    let active = awake || b.inflation > 0.0;
    if active != b.colliders_off {
        return;
    }
    if let Some(mut en) = world.get_mut::<Engine>(e) {
        en.0.balloon.colliders_off = !active;
    }
    crate::entity::colliders::move_colliders(world, e);
}

/// The prefab parts `e` has while its `balloonColliders` are inactive: all but those under the
/// field's GameObjects. `None`: not a balloon with them off.
pub fn keep<'a>(world: &World, e: Entity, lib: &'a ColliderLibrary) -> Option<impl Fn(usize, &Part) -> bool + 'a> {
    world.get::<Engine>(e).filter(|en| en.0.kind == Kind::Balloon && en.0.balloon.colliders_off)?;
    let id = world.get::<Networkable>(e)?.prefab_id;
    let off = field_parts::paths(world, id, "balloonColliders")?;
    Some(move |i: usize, _: &Part| !field_parts::under(lib, id, i, &off))
}
