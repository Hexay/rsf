//! Entities' own Prevent_Building colliders (e.g. the halloween portal's 15 m sphere), read only
//! by `DeployVolume`'s trigger-colliding overlap. Placed per query at the entity's transform:
//! a stored component would move entities between archetypes and reorder other queries.

use bevy_ecs::prelude::*;
use rsf_physics::{Geom, Obb, Volume};

use crate::deployable::farm::workbench_bonus;
use crate::entity::bounds::{instantiate_rotation, scale_of};
use crate::entity::{Networkable, Transform};
use crate::physics::Physics;

/// The entities whose Prevent_Building colliders `volume` overlaps, by net id, with the monument
/// name of the first overlapping collider.
pub fn overlapping(world: &World, volume: &Volume) -> Vec<(Entity, String)> {
    let Some(phys) = world.get_resource::<Physics>() else {
        return Vec::new();
    };
    let Some(mut q) = world.try_query::<(Entity, &Networkable, &Transform)>() else {
        return Vec::new();
    };
    let mut hits: Vec<(u64, Entity, String)> = Vec::new();
    let mut placed = Vec::new();
    for (e, n, tf) in q.iter(world) {
        if crate::deployable::ctx::is(world, e, "Workbench")
            && workbench_bonus::prevent_building_zones(world, e).iter().any(|z| Geom::Box(Obb { center: z.position, rotation: z.rotation, half: z.extents }).overlaps(volume))
        {
            hits.push((n.id.0, e, String::new()));
            continue;
        }
        if phys.library.prevent(n.prefab_id).is_empty() {
            continue;
        }
        placed.clear();
        phys.library.instantiate_prevent(
            n.prefab_id,
            tf.position.into(),
            instantiate_rotation(world, e),
            scale_of(world, e),
            &mut placed,
        );
        if let Some((_, m)) = placed.iter().find(|(c, _)| c.geom.overlaps(volume)) {
            hits.push((n.id.0, e, m.clone()));
        }
    }
    hits.sort_unstable_by_key(|h| h.0);
    hits.into_iter().map(|(_, e, m)| (e, m)).collect()
}
