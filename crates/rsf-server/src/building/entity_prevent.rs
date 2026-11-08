//! Entities' own Prevent_Building colliders (e.g. the halloween portal's 15 m sphere): placed with
//! the entity like its solid colliders, read only by `DeployVolume`'s trigger-colliding overlap.

use bevy_ecs::prelude::*;
use rsf_physics::{Geom, Volume};

use crate::entity::bounds::{rotation_of, scale_of};
use crate::entity::{Networkable, Transform};
use crate::physics::Physics;

/// The entity's Prevent_Building colliders where it stands, each with its monument tag's name.
#[derive(Component, Debug, Default)]
pub struct EntityPrevent(pub Vec<(Geom, String)>);

/// (Re)places `e`'s prefab Prevent_Building colliders; none for a prefab without any.
pub fn place(world: &mut World, e: Entity) {
    let Some(phys) = world.get_resource::<Physics>().cloned() else {
        return;
    };
    let (Some(net), Some(tf)) = (world.get::<Networkable>(e), world.get::<Transform>(e)) else {
        return;
    };
    if phys.library.prevent(net.prefab_id).is_empty() {
        return;
    }
    let mut placed = Vec::new();
    phys.library.instantiate_prevent(net.prefab_id, tf.position.into(), rotation_of(world, e), scale_of(world, e), &mut placed);
    let geoms = placed.into_iter().map(|(c, m)| (c.geom, m)).collect();
    world.entity_mut(e).insert(EntityPrevent(geoms));
}

/// The entities whose Prevent_Building colliders `volume` overlaps, by net id, with the monument
/// name of the first overlapping collider.
pub fn overlapping(world: &World, volume: &Volume) -> Vec<(Entity, String)> {
    let Some(mut q) = world.try_query::<(Entity, &Networkable, &EntityPrevent)>() else {
        return Vec::new();
    };
    let mut hits: Vec<(u64, Entity, String)> = q
        .iter(world)
        .filter_map(|(e, n, p)| {
            p.0.iter()
                .find(|(g, _)| g.overlaps(volume))
                .map(|(_, m)| (n.id.0, e, m.clone()))
        })
        .collect();
    hits.sort_unstable_by_key(|h| h.0);
    hits.into_iter().map(|(_, e, m)| (e, m)).collect()
}
