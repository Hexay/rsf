//! BaseNetworkable/BaseEntity fields every entity has, by vanilla name (crate::vector).

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use crate::deployable::small::misc_port::LastLootedBy;
use crate::entity::Networkable;
use crate::entity::held::Held;
use crate::entity::saved::Restored;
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

// no server code writes it (BaseEntity.cs: initialiser `true` only)
inventory::submit! {
    super::Field {
        path: "<isAnimatorVisible>k__BackingField",
        read: |w, e| prefab_is(w, e, "BaseEntity")?.then_some(V::Bool(true)),
        set: None,
    }
}

// a destroyed pre node is refused before the build (`vector::scope::build_nodes`): any built one is alive
inventory::submit! {
    super::Field {
        path: "<IsDestroyed>k__BackingField",
        read: |w, e| w.get::<Networkable>(e).map(|_| V::Bool(false)),
        set: None,
    }
}

fn lootable(w: &World, e: Entity) -> bool {
    ["StorageContainer", "ContainerIOEntity", "DroppedItemContainer", "IndustrialCrafter"].iter().any(|t| prefab_is(w, e, t) == Some(true))
}

inventory::submit! {
    super::Field {
        path: "<LastLootedBy>k__BackingField",
        read: |w, e| lootable(w, e).then(|| V::Id(w.get::<LastLootedBy>(e).map_or(0, |l| l.0))),
        set: Some(|w, e, v| {
            let id = int(v)?;
            if w.get::<LastLootedBy>(e).map_or(0, |l| l.0) != id {
                w.entity_mut(e).insert(LastLootedBy(id));
            }
            Ok(())
        }),
    }
}

fn parent_bone(w: &World, e: Entity) -> Option<V> {
    w.get::<Networkable>(e)?;
    let owned = || w.get::<Held>(e).filter(|h| h.owner.is_some()).map(|h| h.bone);
    Some(V::from(w.get::<Parented>(e).map(|p| p.bone).or_else(owned).or_else(|| held_bone(w, e)).map_or(0, u64::from)))
}

/// The bone a slot or restored child holds before PostServerLoad parents it (`children::parent_bone_of`).
fn held_bone(w: &World, e: Entity) -> Option<u32> {
    crate::children::parent_bone_of(w, e).map(|(_, b)| b)
}

/// A restored child still waiting on PostServerLoad: parent it for real, as a load does. A parent
/// whose prefab has no bones.json entry can't place it, so the vector is unmodelled, not passed on paper.
fn attach_restored(w: &mut World, e: Entity, parent: Entity, bone: u32) -> Result<(), String> {
    let prefab = w.get::<Networkable>(parent).map(|n| n.prefab_id);
    if !prefab.is_some_and(|p| crate::truth::bones::get(w).0.contains_key(&p)) {
        return Err(crate::vector::fields::UNMODELLED.into());
    }
    let (kept, at) = crate::children::parenting::bone_pose(w, parent, bone);
    crate::children::parenting::attach_restored(w, e, parent, kept, at);
    Ok(())
}

inventory::submit! {
    super::Field {
        path: "parentBone",
        read: parent_bone,
        set: Some(|w, e, v| {
            let bone = u32::try_from(int(v)?).map_err(|_| format!("bone {v}"))?;
            if let Some(mut p) = w.get_mut::<Parented>(e) {
                p.bone = bone;
                return Ok(());
            }
            // ours parents a held entity through `Held`
            if let Some(mut h) = w.get_mut::<Held>(e).filter(|h| h.owner.is_some()) {
                h.bone = bone;
                return Ok(());
            }
            // unparented: vanilla's SetParent(null) leaves 0
            if bone == 0 {
                return Ok(());
            }
            match crate::children::parent_bone_of(w, e) {
                // a template slot child is already parented in ours (`slots::Child`)
                Some((_, b)) if b == bone && w.get::<crate::base::slots::Child>(e).is_some() => Ok(()),
                Some((p, b)) if b == bone => attach_restored(w, e, p, bone),
                _ => Err(match w.get::<Restored>(e).and_then(|r| r.0.parent.as_deref()) {
                    Some(p) => format!("net id {} not built", p.uid.0),
                    None => format!("parentBone {bone} on an unparented entity"),
                }),
            }
        }),
    }
}
