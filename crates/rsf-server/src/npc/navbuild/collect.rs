//! `BackgroundTileBuilder.DoInitialWorkOnMainThread`: the colliders a tile's expanded bounds
//! overlap (map statics + live entities) as build sources, whether the tile builds hi-res, and the
//! gate doors whose volumes it bakes (`gates`).

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, NO_MESH, Part, PartShape, Trs};
use rsf_physics::math::{Quat, Vec3};

use super::gates::{self, GateDoor};
use super::statics::{self, Aabb, Item};
use super::{MapInputs, matrix};
use crate::entity::bounds::scale_of;
use crate::entity::colliders::{ColliderStage, EntityColliders};
use crate::entity::{Networkable, Transform};
use crate::truth::Prefabs;

/// A tile's collected sources.
pub struct Collected {
    pub items: Vec<Item>,
    pub hi_res: bool,
    /// The tile's gate doors, `HashSet<Door>` insertion order.
    pub gates: Vec<GateDoor>,
}

/// Whether a prefab's colliders never reach a tile: tree entities (`TreeEntity.IncludeInNavmesh`
/// false but on `VineSwingingTree`). TODO: boats (`PlayerBoat.IsPartOfPlayerBoat`).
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

/// The root-local positions of `prefab`'s embedded children that are [`skipped`]: the baked prefab
/// holds their colliders, which vanilla reaches as the child entity's (a deep sea island's palms).
fn skipped_embedded(world: &World, prefab: u32) -> Vec<Vec3> {
    let Some(defs) = world.get_resource::<crate::children::templates::ChildTemplates>().and_then(|t| t.get(prefab)) else { return Vec::new() };
    let prefabs = world.get_resource::<Prefabs>();
    defs.iter().filter(|d| d.embedded && skipped(prefabs, d.prefab)).map(|d| d.pos).collect()
}

pub(super) fn root_of(world: &World, e: Entity) -> Option<Trs> {
    world.get::<Transform>(e)?;
    let (position, rotation) = crate::entity::child_colliders::pose(world, e);
    Some(Trs { position, rotation, scale: scale_of(world, e) })
}

/// `e`'s prefab colliders in the overlap mask at its pose (destruction stage applied), each with
/// its shape centre in the entity's root space.
fn entity_parts(world: &World, lib: &ColliderLibrary, e: Entity, prefab: u32) -> Vec<(Item, [f32; 3])> {
    root_of(world, e).map_or_else(Vec::new, |root| entity_parts_at(world, lib, e, prefab, &root))
}

const IDENTITY: Trs = Trs { position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE };

/// The largest distance from the root of any stage-0 part's AABB corner, posed at the identity.
/// Under a uniform root scale `s`, every part's world AABB lies in the cube of half-side
/// `s × reach` about the root's position (`T·R·S` maps the identity pose's corners).
fn prefab_reach(lib: &ColliderLibrary, prefab: u32) -> f32 {
    let parts = lib.prefab(prefab).unwrap_or_default().iter().cloned().chain(crate::deep_sea_terrain::runtime_parts(prefab));
    parts
        .filter_map(|p| statics::item(lib, &p, &IDENTITY))
        .map(|i| (0..3).map(|k| i.aabb.0[k].abs().max(i.aabb.1[k].abs()).powi(2)).sum::<f32>().sqrt())
        .fold(0.0, f32::max)
}

/// An entity whose colliders a tile may hold, at its pose.
pub struct Live {
    e: Entity,
    prefab: u32,
    root: Trs,
    /// A box round all its parts (see [`prefab_reach`]); `None` where the bound doesn't hold: a later destruction
    /// stage's meshes, dungeon cells, a non-uniform scale.
    within: Option<Aabb>,
}

impl Live {
    /// The box round all its parts, measured where [`prefab_reach`]'s doesn't hold; `None`: it has none.
    pub(super) fn measure(&mut self, world: &World, lib: &ColliderLibrary) -> Option<Aabb> {
        if self.within.is_none() {
            let parts = entity_parts_at(world, lib, self.e, self.prefab, &self.root);
            self.within = parts.into_iter().map(|(i, _)| i.aabb).reduce(statics::union);
        }
        self.within
    }
}

/// Every such entity, by net id: one list serves all tiles collected while the world stands still.
pub fn live(world: &mut World, inputs: &MapInputs, lib: &ColliderLibrary) -> Vec<Live> {
    ids(world).into_iter().filter_map(|id| live_one(world, inputs, lib, id)).collect()
}

/// The entities [`live_one`] may find, by net id (net id, entity, prefab).
pub(super) fn ids(world: &mut World) -> Vec<(u64, Entity, u32)> {
    let mut q = world.query_filtered::<(Entity, &Networkable), (With<EntityColliders>, With<Transform>)>();
    let mut ids: Vec<(u64, Entity, u32)> = q.iter(world).map(|(e, n)| (n.id.0, e, n.prefab_id)).collect();
    ids.sort_unstable_by_key(|x| x.0);
    ids
}

pub(super) fn live_one(world: &World, inputs: &MapInputs, lib: &ColliderLibrary, (_, e, prefab): (u64, Entity, u32)) -> Option<Live> {
    if skipped(world.get_resource::<Prefabs>(), prefab) {
        return None;
    }
    let root = root_of(world, e)?;
    let within = within(world, e, &root, || inputs.memo.reach(prefab, || prefab_reach(lib, prefab)));
    Some(Live { e, prefab, root, within })
}

fn within(world: &World, e: Entity, root: &Trs, reach: impl FnOnce() -> f32) -> Option<Aabb> {
    let s = root.scale;
    if world.get::<ColliderStage>(e).is_some_and(|s| s.0 != 0)
        || world.get::<crate::spawn_group::dungeon_cells::DungeonCells>(e).is_some_and(|c| !c.0.is_empty())
        || s.x != s.y
        || s.x != s.z
    {
        return None;
    }
    // margin over the posing's rounding at world coordinates
    let r = reach() * s.x.abs() * 1.001 + 0.1;
    let c = [root.position.x, root.position.y, root.position.z];
    Some((c.map(|v| v - r), c.map(|v| v + r)))
}

fn entity_parts_at(world: &World, lib: &ColliderLibrary, e: Entity, prefab: u32, root: &Trs) -> Vec<(Item, [f32; 3])> {
    let root = *root;
    let id = IDENTITY;
    let stage = world.get::<ColliderStage>(e).map_or(0, |s| s.0);
    let keep = crate::vehicle::conditionals::keep(world, e, lib);
    let skipped_children = skipped_embedded(world, prefab);
    let at =|p: &Part, k: usize| matrix::chain(&id, &p.chain[..=k])[3];
    let under = |p: &Part, c: Vec3| (0..p.chain.len()).any(|k| at(p, k)[..3].iter().zip([c.x, c.y, c.z]).all(|(a, b)| (a - b).abs() < 1e-3));
    let own = |p: &Part| skipped_children.is_empty() || !skipped_children.iter().any(|&c| under(p, c));
    let all = lib.prefab(prefab).unwrap_or_default().iter().filter(|p| keep.as_ref().is_none_or(|k| k(p)) && own(p));
    let runtime = crate::deep_sea_terrain::runtime_parts(prefab);
    let parts = all.filter_map(|p| staged(lib, prefab, stage, p)).chain(runtime);
    let mut out: Vec<_> = parts.filter_map(|p| Some((statics::item(lib, &p, &root)?, statics::item(lib, &p, &id)?.centre(lib)))).collect();
    let cells = world.get::<crate::spawn_group::dungeon_cells::DungeonCells>(e).map_or(&[][..], |c| c.0.as_slice());
    for &(cell, at) in cells {
        let at: Vec3 = at.into();
        let (placed, local) = (Trs { position: at, ..id }, Trs { position: at - root.position, ..id });
        out.extend(lib.prefab(cell).unwrap_or_default().iter().filter_map(|p| Some((statics::item(lib, p, &placed)?, statics::item(lib, p, &local)?.centre(lib)))));
    }
    out
}

/// `e`'s prefab colliders in the overlap mask at its pose (destruction stage applied).
pub fn entity_items(world: &World, lib: &ColliderLibrary, e: Entity, prefab: u32) -> Vec<Item> {
    entity_parts(world, lib, e, prefab).into_iter().map(|(i, _)| i).collect()
}

/// `Door.IsNpcOpenable` of a live door.
pub(super) fn npc_openable(world: &World, e: Entity) -> Option<bool> {
    crate::base::door_model::model(world, e).map(|d| d.can_npc_open && !d.def.is_security_door)
}

fn pose(world: &World, e: Entity) -> rsf_nav::build::tile::Mat4 {
    root_of(world, e).map_or([[0.0; 4]; 4], |r| matrix::trs(&r))
}

/// Every collider of `live` overlapping `aabb` (door rules applied, gate doors into `gates`),
/// and whether one is a building block's.
fn entities<'a>(world: &World, live: impl Iterator<Item = &'a Live>, inputs: &MapInputs, lib: &ColliderLibrary, aabb: &Aabb, out: &mut Vec<Item>, gates: &mut Vec<GateDoor>) -> bool {
    let prefabs = world.get_resource::<Prefabs>();
    let (dn, mut hi) = (&inputs.doors, false);
    for &Live { e, prefab, ref root, .. } in live.filter(|l| l.within.is_none_or(|b| statics::overlaps(&b, aabb))) {
        let before = out.len();
        let openable = npc_openable(world, e);
        for (mut i, local) in entity_parts_at(world, lib, e, prefab, root) {
            if !(statics::overlaps(&i.aabb, aabb) && super::overlap::touches(lib, &i, aabb)) {
                continue;
            }
            if dn.is_gate(prefab) && !gates.iter().any(|g| g.entity == e) {
                gates.extend(gates::gate_door(dn, world, e, prefab, pose(world, e)));
            }
            if dn.is_source(prefab, local, openable) {
                i.unwalkable = inputs.statics.vols.prefab_hit(prefab, local);
                out.push(i);
            }
        }
        hi |= out.len() > before && building_block(prefabs, prefab);
    }
    hi
}

/// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.DoInitialWorkOnMainThread
/// The entities' part of tile `aabb` (its expanded bounds): what `live` holds there now; [`Collected::over`] adds the
/// map's. `force_hi` = `RustNavmesh.ForceHiRes`.
#[crate::probe::hit]
pub fn collect<'a>(world: &mut World, live: impl Iterator<Item = &'a Live>, inputs: &MapInputs, lib: &ColliderLibrary, aabb: &Aabb, force_hi: bool) -> Collected {
    let (mut items, mut gates) = (Vec::new(), Vec::new());
    let hi_res = entities(world, live, inputs, lib, aabb, &mut items, &mut gates) || force_hi;
    gates::collect_reaching(&inputs.doors, world, aabb, pose, &mut gates);
    Collected { items, hi_res, gates }
}

impl Collected {
    /// With the map's sources of tile `aabb` (`MapInputs::statics_touching`) before the entities'; any thread's work.
    pub fn over(self, mut statics: Vec<Item>, inputs: &MapInputs, aabb: &Aabb) -> Self {
        let hi_res = self.hi_res || inputs.statics.in_tunnel(aabb) || statics.iter().any(|i| i.hi_res);
        statics.retain(|i| !i.hi_res);
        statics.extend(self.items);
        Self { items: statics, hi_res, gates: self.gates }
    }
}
