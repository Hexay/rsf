//! The Bradley's colliders as PhysX holds them: the turret's convex is a child of `mainTurret`, so
//! it follows the turret's yaw; the library bakes the prefab pose.

use bevy_ecs::prelude::*;
use rsf_physics::library::Trs;

use super::Bradley;
use super::data::BradleyData;
use crate::entity::colliders::EntityColliders;

/// After `move_colliders`: re-place every part under `mainTurret` with its current local rotation.
pub(super) fn pose_turret(world: &mut World, e: Entity) {
    let Some(yaw) = world.get::<Bradley>(e).map(|b| b.parts[0]) else { return };
    let Some(turret) = world.resource::<BradleyData>().chain("mainTurret").last().map(|(_, l)| l.position) else { return };
    let (Some(phys), Some(net), Some(tf)) = (
        world.get_resource::<crate::physics::Physics>().cloned(),
        world.get::<crate::entity::Networkable>(e).map(|n| (n.prefab_id, n.id)),
        world.get::<crate::entity::Transform>(e).map(|t| t.position),
    ) else {
        return;
    };
    let Some(parts) = phys.library.prefab(net.0) else { return };
    let root = Trs {
        position: tf.into(),
        rotation: rsf_physics::math::unity::normalize_on_store(crate::entity::bounds::instantiate_rotation(world, e)),
        scale: rsf_physics::Vec3::ONE,
    };
    let owner = crate::entity::colliders::owner(net.1);
    let Some(mut handles) = world.get_mut::<EntityColliders>(e) else { return };
    if handles.0.len() != parts.len() {
        return;
    }
    for (part, handle) in parts.iter().zip(handles.0.iter_mut()) {
        let Some(k) = part.chain.iter().position(|l| l.position == turret) else { continue };
        let mut posed = part.clone();
        posed.chain[k].rotation = yaw;
        let Some(geom) = phys.library.place_part(&posed, &root, None) else { continue };
        if phys.world.on_body(*handle) {
            phys.world.set_dynamic_geom(*handle, geom);
            continue;
        }
        phys.world.remove_dynamic(*handle);
        *handle = phys.world.add_dynamic(rsf_physics::Collider { geom, layer: part.layer, owner });
    }
}
