//! Independent navmeshes registered after boot (`RustNavigation.AddNavmesh`/`RemoveNavmesh`): deep
//! sea islands' `MonumentNavMesh` (`deep_sea_nav`), mine dungeons' ([`dungeon`]) and `buildOnEnable` prefabs
//! such as ghost ships (truth indnav.json `prefabs`). Without live NPC navigation none registers.

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use rsf_physics::{Vec3, quat, v3};

use super::indnav::IndNav;
use super::queue::{self, TileBuilder};
use crate::entity::Networkable;
use crate::npc::brain::NpcAi;
use crate::spawn_group::dungeon_cells::DungeonCells;

/// The independent navmesh an entity's `IndependantNavmesh` registered.
#[derive(Component, Debug, Clone, Copy)]
pub struct OwnNav(pub usize);

/// Whether runtime navmeshes register (the builder and the NPC navigation run).
pub fn live(world: &World) -> bool {
    world.contains_resource::<TileBuilder>() && world.contains_resource::<NpcAi>()
}

/// `e`'s pose composed with its prefab-space navmesh node (`pos`, `rot`).
fn node_pose(world: &World, e: Entity, pos: [f32; 3], rot: [f32; 4]) -> Option<(Vec3, [f32; 4])> {
    let p = crate::entity::bounds::position(world, e)?;
    let q = crate::entity::bounds::rotation_of(world, e);
    let q = quat(q.x, q.y, q.z, q.w);
    let w = q.mul_native(quat(rot[0], rot[1], rot[2], rot[3]));
    Some((v3(p.x, p.y, p.z) + q.rotate(v3(pos[0], pos[1], pos[2])), [w.x, w.y, w.z, w.w]))
}

/// A navmesh over `e`'s node at prefab-space `pos`/`rot` (the default's build payload).
pub fn nav_at(world: &World, e: Entity, pos: [f32; 3], rot: [f32; 4], size: [f32; 3], can_move: bool, force_hi_res: bool) -> Option<IndNav> {
    let (p, r) = node_pose(world, e, pos, rot)?;
    let name = world.get::<Networkable>(e).map_or_else(String::new, |n| n.prefab_id.to_string());
    Some(IndNav::new(name, p, r, size, can_move, force_hi_res, &world.get_resource::<TileBuilder>()?.grid(None).p))
}

#[crate::probe::hit]
/// port: Rust.Ai.Gen2.Nav.RustNavigation.AddNavmesh
/// Registers `n` and runs its `Rebuild`: every tile queued for the background builder, or with
/// `synchronous` (`canMove || synchronous`) built and landed now. Returns its index.
pub fn add(world: &mut World, n: IndNav, synchronous: bool) -> Option<usize> {
    let lib = world.resource::<crate::config::ServerConfig>().ai.rustnative.clone();
    let mut ai = world.remove_resource::<NpcAi>()?;
    let i = world.get_resource_mut::<TileBuilder>().map(|mut b| {
        let mesh = n.mesh(lib.as_deref());
        let i = b.add(n, !synchronous);
        ai.ind.push(mesh);
        i
    });
    let mut added = Vec::new();
    if let (Some(i), true, Some(nav)) = (i, synchronous, ai.nav.as_mut()) {
        added = queue::build_now(world, nav.get_mut(), &mut ai.ind, i);
    }
    tracing::debug!(target: "rsf_server::navbuild", "navbuild add {i:?} sync {synchronous}");
    world.insert_resource(ai);
    super::doorflags::with_nav(world, |w, g, nav| {
        if let (Some(i), Some(b)) = (i, w.get_resource::<TileBuilder>()) {
            for (n, t) in added {
                g.on_tile_built(w, b.grid(n), t);
            }
            g.reassert_in_bounds(w, nav, &b.grid(Some(i)).p.bounds);
        }
    });
    i
}

#[crate::probe::hit]
/// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.OnDisable — `RemoveNavmesh`, the native mesh disposed.
pub fn remove(world: &mut World, i: usize) {
    if let Some(mut b) = world.get_resource_mut::<TileBuilder>() {
        b.remove(i);
    }
    if let Some(mut ai) = world.get_resource_mut::<NpcAi>()
        && let Some(m) = ai.ind.get_mut(i)
    {
        m.nav = None;
    }
}

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.IsBuilt — of independent navmesh `i`.
#[crate::probe::hit]
pub fn is_built(world: &World, i: usize) -> bool {
    world.get_resource::<NpcAi>().and_then(|ai| ai.ind.get(i)).is_some_and(|m| m.is_built())
}

/// Whether the navmesh `FindNavmeshAtPosition` finds at `p` is still building; `None` when no
/// independent navmesh holds `p`.
pub fn building_at(world: &World, p: [f32; 3]) -> Option<bool> {
    let ai = world.get_resource::<NpcAi>()?;
    super::indnav::find_index(&ai.ind, p).map(|i| !ai.ind[i].is_built())
}

#[crate::probe::hit]
/// port: Rust.Ai.Gen2.Nav.IndependantNavmesh.OnEnable — a `buildOnEnable` prefab's navmesh
/// registers at instantiate; call once the entity's own colliders are placed (the synchronous
/// build collects them).
pub fn on_enable(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(p) = world.get_resource::<TileBuilder>().and_then(|b| b.prefab_nav(prefab)).filter(|p| p.build_on_enable).cloned() else { return };
    if !live(world) {
        return;
    }
    let Some(n) = nav_at(world, e, p.position, p.rotation, p.size, p.can_move, p.force_hi_res) else { return };
    if let Some(i) = add(world, n, p.can_move) {
        world.entity_mut(e).insert(OwnNav(i));
    }
}

#[crate::probe::hit]
/// port: ProceduralDynamicDungeon.UpdateNavMesh — `MonumentNavMesh.UpdateNavMeshAndWait` outside the default navmesh:
/// the dungeon's own navmesh, queued; one the map's dump holds already becomes the dungeon's. Call once its cells'
/// colliders are placed. TODO: the Xmas dungeon and the bunkers, whose sizes no dump holds.
pub fn dungeon(world: &mut World, e: Entity) {
    if !live(world) || world.get::<OwnNav>(e).is_some() || !crate::npc::brain::wake_trigger::setup_ai_ran(world) {
        return;
    }
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(at) = crate::entity::bounds::position(world, e).map(|p| [p.x, p.y, p.z]) else { return };
    let b = world.resource::<TileBuilder>();
    if b.grid(None).p.bounds.contains(at) {
        return;
    }
    let dumped = b.centred_on(at);
    let Some(p) = b.prefab_nav(prefab).cloned() else { return };
    let added = || nav_at(world, e, p.position, p.rotation, p.size, p.can_move, p.force_hi_res);
    let i = match dumped {
        Some(i) => Some(i),
        None => added().and_then(|n| add(world, n, p.can_move)),
    };
    if let Some(i) = i {
        world.entity_mut(e).insert(OwnNav(i));
    }
}

/// The save's entities' [`on_enable`]s and [`dungeon`]s, once the default navmesh is there (the builder needs its
/// payload), in uid order.
/// TODO(exact): vanilla builds each as its record is created, without the colliders of the records after it.
pub fn restored(world: &mut World) {
    let mut all = world.query::<(Entity, &Networkable, Has<DungeonCells>)>();
    let mut ids: Vec<(u64, Entity, bool)> = all.iter(world).map(|(e, n, d)| (n.id.0, e, d)).collect();
    ids.sort_unstable();
    for (_, e, is_dungeon) in ids {
        if is_dungeon {
            dungeon(world, e);
        } else {
            on_enable(world, e);
        }
    }
}

/// The kill of an entity that registered a navmesh (`OnDisable`).
pub fn on_kill(world: &mut DeferredWorld, e: Entity) {
    if let Some(OwnNav(i)) = world.get::<OwnNav>(e).copied() {
        world.commands().queue(move |w: &mut World| remove(w, i));
    }
}
