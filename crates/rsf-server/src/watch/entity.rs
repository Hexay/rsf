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

// a `SetParent` child's world rotation; roots are the spawn's (vector::fields::SPAWN_KEYS), and
// template/slot children aren't modelled in Unity's frame (a seat's bone, a container's door)
inventory::submit! {
    super::Field {
        path: "transform.rotation",
        read: |w, e| crate::children::parenting::world_pose(w, e).map(|(_, q)| V::from(q)),
        set: None,
    }
}

inventory::submit! {
    super::Field {
        path: "<OwnerID>k__BackingField",
        read: |w, e| w.get::<Networkable>(e).map(|_| V::Id(crate::deployable::signs::access::owner(w, e))),
        set: Some(|w, e, v| {
            let id = int(v)?;
            if crate::deployable::signs::access::owner(w, e) != id {
                crate::deployable::signs::access::set_owner(w, e, id);
            }
            Ok(())
        }),
    }
}

fn prefab_is(w: &World, e: Entity, ty: &str) -> Option<bool> {
    let id = w.get::<Networkable>(e)?.prefab_id;
    Some(w.get_resource::<crate::truth::prefabs::Prefabs>()?.get(id)?.is(ty))
}

// vanilla writes it at runtime only on held entities (RepairBench, PlayerInventory): 0 elsewhere unless loaded
inventory::submit! {
    super::Field {
        path: "attachmentID",
        read: |w, e| match w.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.base_entity.as_deref()) {
            Some(b) => Some(V::Id(b.attachment_id)),
            None => (!prefab_is(w, e, "HeldEntity")?).then_some(V::Id(0)),
        },
        set: None,
    }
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
