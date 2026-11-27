//! The launcher's colliders (`Rotator/hRotator/…`) turn with the rotators in Unity; the bake
//! holds them at the prefab pose, so each aim change re-places them in place.

use bevy_ecs::prelude::*;
use rsf_physics::library::{Part, Trs};
use rsf_physics::math::unity::normalize_on_store;

use super::Mlrs;
use crate::entity::Networkable;
use crate::entity::colliders::EntityColliders;
use crate::physics::Physics;

/// `part` with the stored rotator rotations on its hRotator / vRotator levels (chain[1], [2]
/// under `Rotator`), or `None` when it hangs off neither.
fn posed(m: &Mlrs, part: &Part) -> Option<Part> {
    let at = |i: usize, p| part.chain.get(i).is_some_and(|t| t.position == p);
    if !at(1, m.def.h_pos) {
        return None;
    }
    let mut out = part.clone();
    out.chain[1].rotation = m.h_local;
    if at(2, m.def.v_pos) {
        out.chain[2].rotation = m.v_local;
    }
    Some(out)
}

/// Moves the rotator parts of `e`'s prefab colliders to `m`'s rotations. Vanilla's
/// `physics.autosynctransforms` is on, so the next query already sees them: call it as soon as
/// the rotations change.
pub fn place(world: &World, e: Entity, m: &Mlrs) {
    let (Some(phys), Some(net), Some(cols)) = (world.get_resource::<Physics>(), world.get::<Networkable>(e), world.get::<EntityColliders>(e)) else {
        return;
    };
    let Some(parts) = phys.library.prefab(net.prefab_id) else { return };    // Gotcha: handles map to parts one to one only while nothing else was instantiated with them.
    if parts.len() != cols.0.len() {
        return;
    }
    let (at, rot) = crate::entity::child_colliders::pose(world, e);
    let root = Trs { position: at, rotation: normalize_on_store(rot), scale: crate::entity::bounds::scale_of(world, e) };
    for (part, &h) in parts.iter().zip(&cols.0) {
        let Some(p) = posed(m, part) else { continue };
        // PhysX keeps a primitive's geometry scale from when the collider was created.
        if let Some(c) = phys.library.place_collider(&p, &root, Some(phys.library.part_scale(part, &root)), 0) {
            phys.world.set_dynamic_geom(h, c.geom, c.px);
        }
    }
}
