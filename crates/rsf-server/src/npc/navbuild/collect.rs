//! `BackgroundTileBuilder.DoInitialWorkOnMainThread`: the colliders a tile's expanded bounds
//! overlap (map statics + live entities) as build sources, and whether the tile builds hi-res.

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, NO_MESH, Part, PartShape, Trs};

use super::statics::{self, Aabb, Item, Kind};
use crate::entity::bounds::{rotation_of, scale_of};
use crate::entity::colliders::{ColliderStage, EntityColliders};
use crate::entity::{Networkable, Transform};
use crate::truth::Prefabs;

/// A tile's collected sources.
pub struct Collected {
    pub items: Vec<Item>,
    pub hi_res: bool,
}

/// Whether a prefab's colliders never reach a tile: tree entities (`TreeEntity.IncludeInNavmesh`
/// false but on `VineSwingingTree`). TODO: navgate/NPC-openable doors (`Door.IsNavGate`), boats.
pub fn skipped(prefabs: Option<&Prefabs>, prefab: u32) -> bool {
    prefabs.and_then(|p| p.get(prefab)).is_some_and(|i| i.is("TreeEntity") && !i.is("VineSwingingTree"))
}

/// Whether the prefab forces hi-res (`baseEntity.Is<BuildingBlock>`).
fn building_block(prefabs: Option<&Prefabs>, prefab: u32) -> bool {
    prefabs.and_then(|p| p.get(prefab)).is_some_and(|i| i.is("BuildingBlock"))
}

/// Stage `stage`'s part for `part` (`StagedResourceEntity.UpdateStage`'s mesh swap); `None` when
/// that stage disables it.
fn staged(lib: &ColliderLibrary, prefab: u32, stage: usize, part: &Part) -> Option<Part> {
    let PartShape::Mesh { mesh, convex } = part.shape else { return Some(part.clone()) };
    let stages = lib.stages(prefab);
    let (Some(first), Some(now)) = (stages.first(), stages.get(stage)) else { return Some(part.clone()) };
    let mesh = match first.iter().position(|&m| m == mesh && m != NO_MESH) {
        Some(i) => now.get(i).copied().filter(|&m| m != NO_MESH)?,
        None => mesh,
    };
    Some(Part { shape: PartShape::Mesh { mesh, convex }, ..part.clone() })
}

/// Every live entity collider overlapping `aabb`, and whether one is a building block's.
fn entities(world: &mut World, lib: &ColliderLibrary, aabb: &Aabb, out: &mut Vec<Item>) -> bool {
    let mut q = world.query_filtered::<(Entity, &Networkable), (With<EntityColliders>, With<Transform>)>();
    let mut ids: Vec<(u64, Entity, u32)> = q.iter(world).map(|(e, n)| (n.id.0, e, n.prefab_id)).collect();
    let prefabs = world.get_resource::<Prefabs>();
    ids.sort_unstable_by_key(|x| x.0);
    let mut hi = false;
    for (_, e, prefab) in ids.into_iter().filter(|x| !skipped(prefabs, x.2)) {
        let before = out.len();
        out.extend(entity_items(world, lib, e, prefab).into_iter().filter(|i| statics::overlaps(&i.aabb, aabb) && super::overlap::touches(lib, i, aabb)));
        hi |= out.len() > before && building_block(prefabs, prefab);
    }
    hi
}

/// `e`'s prefab colliders in the overlap mask at its pose (destruction stage applied).
pub fn entity_items(world: &World, lib: &ColliderLibrary, e: Entity, prefab: u32) -> Vec<Item> {
    let Some(tf) = world.get::<Transform>(e) else { return Vec::new() };
    let root = Trs { position: tf.position.into(), rotation: rotation_of(world, e), scale: scale_of(world, e) };
    let stage = world.get::<ColliderStage>(e).map_or(0, |s| s.0);
    let parts = lib.prefab(prefab).unwrap_or_default().iter().filter_map(|p| staged(lib, prefab, stage, p));
    parts.filter_map(|p| statics::item(lib, &p, &root)).collect()
}

/// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.DoInitialWorkOnMainThread
/// The sources of tile `aabb` (its expanded bounds); `force_hi` = `RustNavmesh.ForceHiRes`.
#[crate::probe::hit]
pub fn collect(world: &mut World, idx: &statics::Index, lib: &ColliderLibrary, aabb: &Aabb, force_hi: bool) -> Collected {
    let touches = |i: &Item| statics::overlaps(&i.aabb, aabb) && super::overlap::touches(lib, i, aabb);
    let mut items: Vec<Item> = idx.items.iter().filter(|i| touches(i)).copied().collect();
    let mut hi_res = force_hi || idx.in_tunnel(aabb) || items.iter().any(|i| i.kind == Kind::HiRes);
    hi_res |= entities(world, lib, aabb, &mut items);
    items.retain(|i| i.kind != Kind::HiRes);
    Collected { items, hi_res }
}
