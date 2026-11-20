//! BaseNetworkable/BaseEntity fields every entity has, by vanilla name (crate::vector).

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use crate::entity::Networkable;
use crate::probe::{V, inventory};
use crate::weapons::world_object::Parented;

fn int(v: &Value) -> Result<u64, String> {
    v.as_u64().ok_or_else(|| format!("not an int: {v}"))
}

inventory::submit! {
    super::Field {
        path: "creationFrame",
        read: |w, e| w.get::<Networkable>(e).map(|n| V::from(n.creation_frame)),
        set: Some(|w, e, v| {
            w.get_mut::<Networkable>(e).ok_or("no Networkable")?.creation_frame = int(v)?;
            Ok(())
        }),
    }
}

/// The parent a save record put `e` under (`SpawnedBy` from `link_restored`), when it isn't
/// `SetParent`-parented: its `Transform` is then local.
pub fn restored_parent(w: &World, e: Entity) -> Option<Entity> {
    if w.get::<Parented>(e).is_some() {
        return None;
    }
    w.get::<crate::entity::saved::Restored>(e)?.0.parent.as_deref().filter(|p| p.uid.0 != 0)?;
    w.get::<crate::children::SpawnedBy>(e).map(|s| s.0)
}

/// World `transform.rotation` of a child, composed as Unity's hierarchy does; None for a root
/// and for a live template child (its `Transform` is already world).
fn child_rotation(w: &World, e: Entity, depth: u8) -> Option<rsf_physics::Quat> {
    use crate::math::unity::transform::{local, store, world_rotation};
    if let Some((_, q)) = crate::children::parenting::world_pose(w, e) {
        return Some(q);
    }
    let p = restored_parent(w, e).filter(|_| depth > 0)?;
    let parent = child_rotation(w, p, depth - 1).unwrap_or_else(|| crate::entity::bounds::transform_rotation(w, p));
    let t = w.get::<crate::entity::Transform>(e)?.rotation;
    // BaseEntity.Load: localRotation = Quaternion.Euler(rot)
    let own = store(crate::math::unity::euler(rsf_physics::v3(t.x, t.y, t.z)));
    let zero = rsf_physics::Vec3::ZERO;
    Some(world_rotation(&[local(zero, parent), local(zero, own)]))
}

// roots are the spawn's (vector::fields::SPAWN_KEYS)
inventory::submit! {
    super::Field { path: "transform.rotation", read: |w, e| child_rotation(w, e, 8).map(V::from), set: None }
}

fn parent_bone(w: &World, e: Entity) -> Option<V> {
    w.get::<Networkable>(e)?;
    Some(V::from(w.get::<Parented>(e).map_or(0, |p| u64::from(p.bone))))
}

inventory::submit! {
    super::Field {
        path: "parentBone",
        read: parent_bone,
        set: Some(|w, e, v| {
            let bone = u32::try_from(int(v)?).map_err(|_| format!("bone {v}"))?;
            match w.get_mut::<Parented>(e) {
                Some(mut p) => p.bone = bone,
                // unparented: vanilla's SetParent(null) leaves 0
                None if bone == 0 => {}
                None => return Err(format!("parentBone {bone} on an unparented entity")),
            }
            Ok(())
        }),
    }
}
