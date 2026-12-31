//! The deep sea's map markers: `DeepSeaFloatingCity.ServerInit` and `DeepSeaIsland.ServerInit`
//! spawn their prefab's `MapMarker` (unsaved: a loaded city or island makes a new one), an
//! island's carrying `IslandType = Variant` (`UIDeepSeaIslandMapMarker._islandType`, sync var 0).

use bevy_ecs::prelude::*;

use crate::deployable::ctx;
use crate::entity::sync_vars;
use crate::probe::V;

/// The types whose ServerInit port spawns the marker (their template markers are skipped).
pub const ROOTS: [&str; 3] = ["DeepSeaIsland", "DeepSeaFloatingCity", "GhostShip"];

/// `DeepSeaIsland.IslandType`, in declaration order.
const ISLAND_TYPES: [&str; 4] = ["Horseshoe", "Blob", "Round", "Line"];

/// `_islandType`'s autosave bytes (`NetWrite.Int32`).
fn island_type(world: &World, e: Entity) -> Option<i32> {
    let b = sync_vars::bytes(world, e)?.get(0..4)?;
    Some(i32::from_le_bytes(b.try_into().ok()?))
}

fn layout(b: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

fn set_island_type(world: &mut World, e: Entity, v: i32) -> Result<(), String> {
    let mut rec = world.get_mut::<crate::entity::saved::Restored>(e).ok_or("no record")?;
    let base = rec.0.base_entity.as_deref_mut().ok_or("no baseEntity")?;
    let b = base.sync_vars.get_or_insert_with(|| vec![0; 4]);
    b.resize(b.len().max(4), 0);
    b[0..4].copy_from_slice(&v.to_le_bytes());
    Ok(())
}

/// `MapMarker.isValid` → `CreateEntity(MapMarker, position, rotation)`, the island's type set,
/// `Spawn`. Loading with a pinned `uid_base`, its id is taken aside (as `children::restored`).
pub fn spawn_map_marker(world: &mut World, e: Entity) {
    let ship = ctx::is(world, e, "GhostShip");
    let field = if ship { "mapMarkerPrefab" } else { "MapMarker" };
    let Some(path) = crate::events::raw_field(world, e, field).and_then(|v| v.as_str().map(str::to_owned)) else { return };
    let Some(prefab) = world.resource::<crate::truth::Prefabs>().id_of(&path) else { return };
    let Some(pos) = world.get::<crate::entity::Transform>(e).map(|t| t.position) else { return };
    let variant = variant(world, e);
    let rot = crate::entity::bounds::rotation_of(world, e);
    let spawn = move |world: &mut World| {
        let stored = crate::entity::bounds::StoredRotation::new(rot);
        let euler = stored.euler;
        let Some(m) = crate::entity::spawn::create_prefab_with(world, None, prefab, pos, euler, crate::math::Vec3::new(1.0, 1.0, 1.0), stored) else { return };
        if ctx::is(world, m, "UIDeepSeaIslandMapMarker") {
            let v = variant.unwrap_or(0);
            // the weaver setter before Spawn: unequal → QueueSyncVar (a PackedSyncVar 0.0333 s on)
            if island_type(world, m).unwrap_or(0) != v && set_island_type(world, m, v).is_ok() {
                sync_vars::queue(world, m, 0, layout);
            }
            if island_type(world, m).is_none() {
                let _ = set_island_type(world, m, 0);
            }
        }
        if ship {
            world.entity_mut(m).insert(crate::children::SpawnedBy(e));
        }
        crate::entity::spawn::finish_entity(world, m);
    };
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>();
    let aside = world.contains_resource::<crate::stability::LoadingSave>() && pins.is_some_and(|p| p.uid_base.is_some());
    if aside { crate::entity::NetIds::aside(world, spawn) } else { spawn(world) }
}

fn variant(world: &World, e: Entity) -> Option<i32> {
    let v = crate::events::raw_field(world, e, "Variant")?;
    ISLAND_TYPES.iter().position(|t| v.as_str() == Some(*t)).map(|i| i as i32)
}

// the prefab's serialized `Variant` (held: ours never changes it)
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "Variant",
        read: |w, e| ctx::is(w, e, "DeepSeaIsland").then(|| V::Int(i64::from(variant(w, e).unwrap_or(0)))),
        set: None,
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "__sync__islandType",
        read: |w, e| ctx::is(w, e, "UIDeepSeaIslandMapMarker").then(|| V::Int(i64::from(island_type(w, e).unwrap_or(0)))),
        set: Some(|w, e, v| set_island_type(w, e, v.as_i64().ok_or_else(|| format!("not an int: {v}"))? as i32)),
    }
}
