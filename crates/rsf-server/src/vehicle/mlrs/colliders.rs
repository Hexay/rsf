//! The launcher's colliders (`Rotator/hRotator/…`) turn with the rotators in Unity; the bake
//! holds them at the prefab pose, so each aim change re-places them in place.

use bevy_ecs::prelude::*;
use rsf_physics::library::{Part, Trs};
use rsf_physics::math::unity::normalize_on_store;
use rsf_physics::{Quat, Vec3};

use super::Mlrs;
use crate::entity::Networkable;
use crate::entity::colliders::EntityColliders;
use crate::physics::Physics;

/// The hRotator's and vRotator's stored local poses.
#[derive(Clone, Copy, PartialEq)]
pub struct Turn([(Vec3, Quat); 2]);

impl Turn {
    fn of(m: &Mlrs) -> Turn {
        Turn([(m.def.h_pos, m.h_local), (m.def.v_pos, m.v_local)])
    }

    /// `part` with the rotators' rotations on their levels (chain[1], [2] under `Rotator`), or `None` when it hangs off neither.
    pub fn posed(&self, part: &Part) -> Option<Part> {
        let [h, v] = self.0;
        let at = |i: usize, p| part.chain.get(i).is_some_and(|t| t.position == p);
        if !at(1, h.0) {
            return None;
        }
        let mut out = part.clone();
        out.chain[1].rotation = h.1;
        if at(2, v.0) {
            out.chain[2].rotation = v.1;
        }
        Some(out)
    }
}

/// An MLRS's, for the PhysX scene's statics.
#[cfg(feature = "physx")]
pub fn turn(world: &World, e: Entity) -> Option<Turn> {
    world.get::<Mlrs>(e).map(Turn::of)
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
    let turn = Turn::of(m);
    for (part, &h) in parts.iter().zip(&cols.0) {
        let Some(p) = turn.posed(part) else { continue };
        // PhysX keeps a primitive's geometry scale from when the collider was created.
        if let Some(c) = phys.library.place_collider(&p, &root, Some(phys.library.part_scale(part, &root)), 0) {
            phys.world.set_dynamic_geom(h, c.geom, c.px);
        }
    }
}
