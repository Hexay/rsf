//! A dropped body's colliders as the sphere integrator's stand-in (docs/server/METABOLISM.md
//! § Dropped items): dropped items through their world model, bags through their own prefab.

use bevy_ecs::prelude::*;
use rsf_physics::library::ColliderLibrary;
use rsf_physics::{Quat, Vec3};

use crate::entity::world_item::{GENERIC_WORLD_PREFAB, WorldItem};
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

/// The sphere over `prefab`'s colliders in `lib`: their joint bounds at an unrotated pose, as
/// `(radius, offset)` = half their height and their centre's height above the pivot. `None`: no
/// colliders. TODO(exact): vanilla simulates a Rigidbody on the real colliders (`childCollider`).
pub fn sphere_of(lib: &ColliderLibrary, prefab: u32) -> Option<(f32, f32)> {
    let parts = lib.placed_parts(prefab, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
    let (lo, hi) = parts.iter().map(|p| p.geom.aabb()).map(|b| (b.min, b.max)).reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))?;
    Some(((hi.y - lo.y) * 0.5, (hi.y + lo.y) * 0.5))
}

/// port: DroppedItem.PostInitShared — the world model `itemid` × `amount` drops as:
/// `Item.GetWorldModel`, or the DroppedItem prefab's `itemModel` when that is invalid.
#[crate::probe::hit]
pub fn item_model(world: &World, itemid: i32, amount: i32) -> u32 {
    let own = world.resource::<ItemDefinitions>().get(itemid).map_or(0, |d| d.world_model_at(amount));
    if own != 0 {
        return own;
    }
    let prefabs = world.resource::<Prefabs>();
    let path = prefabs.id_of(GENERIC_WORLD_PREFAB).and_then(|id| prefabs.get(id)?.fields.item_model.as_deref());
    let path = path.unwrap_or_else(|| panic!("entities.json: {GENERIC_WORLD_PREFAB} has no DroppedItem itemModel"));
    match world.resource::<StringPool>().get(path) {
        0 => panic!("stringpool.json: DroppedItem itemModel {path} is not pooled"),
        id => id,
    }
}

/// An `ItemPickup`'s world model: its prefab's own `itemModel`, since `PostInitShared` runs before
/// `ItemPickup.Spawn` (or a loading save) gives it its item.
pub fn pickup_model(world: &World, e: Entity) -> Option<u32> {
    let info = world.resource::<Prefabs>().get(world.get::<crate::entity::Networkable>(e)?.prefab_id)?;
    info.fields.item_pickup.as_ref()?;
    Some(world.resource::<StringPool>().get(info.fields.item_model.as_deref()?)).filter(|&id| id != 0)
}

/// The world model the world item `e` carries; None for any other entity.
pub fn model_of(world: &World, e: Entity) -> Option<u32> {
    let w = world.get::<WorldItem>(e)?;
    Some(pickup_model(world, e).unwrap_or_else(|| item_model(world, w.0.itemid, w.0.amount)))
}

/// `itemid` × `amount`'s sphere (`sphere_of` its `item_model` in the world models library).
/// `None`: a model without colliders (rockingchair3's); vanilla's body then touches nothing.
pub fn item_sphere(world: &World, itemid: i32, amount: i32) -> Option<(f32, f32)> {
    let model = item_model(world, itemid, amount);
    sphere_of(&world.resource::<crate::physics::Physics>().world_models, model)
}
