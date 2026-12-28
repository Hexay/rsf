//! `BuildingBlock`'s server skin: `ChangeSkin`'s conditional model state (which variant prefabs
//! the block's neighbours call for — a wall's full/left/right, a roof's edges), the colliders that
//! come with it (the skin's own plus each set, server-side model's: a wall skin has none of its
//! own), and the neighbour refresh queue (`BuildingBlock.updateSkinQueueServer`).

mod conditional_env;
pub mod conditions;
pub mod defs;

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;

pub use defs::ConditionalDefs;

use super::{Block, Placed};
use crate::entity::bounds::instantiate_rotation;
use crate::entity::colliders::{EntityColliders, owner, remove_colliders};
use crate::entity::{NetworkDirty, Networkable, Transform};
use crate::physics::Physics;
use crate::stability::Links;
use crate::stability::links::{LoadingSave, entity_links};
use crate::truth::StringPool;

/// `lastGrade`, `lastSkinID`, `lastModelState`: what the current skin was built for.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Skin {
    grade: i32,
    skin: u64,
    model_state: u64,
}

/// `updateSkinQueueServer` (ObjectWorkQueue: FIFO, each block once until it runs).
#[derive(Resource, Debug, Default)]
pub struct SkinQueue {
    queue: VecDeque<Entity>,
    queued: HashSet<Entity>,
}

impl SkinQueue {
    fn add(&mut self, e: Entity) {
        if self.queued.insert(e) {
            self.queue.push_back(e);
        }
    }
}

/// port: BuildingBlock.UpdateSkin (server: no deferred change) — `NeedsSkinChange`, then ChangeSkin.
#[crate::probe::hit]
pub fn update_skin(world: &mut World, e: Entity, force: bool) {
    let Some(b) = world.get::<Block>(e).copied() else {
        return;
    };
    let current = world.get::<Skin>(e).copied();
    if !force && current == Some(Skin { grade: b.grade, skin: b.skin, model_state: b.model_state }) {
        return;
    }
    change_skin(world, e, force);
    crate::entity::cast_noclip::mark_placed(world, e);
}

/// port: BuildingBlock.ChangeSkin() — the grade's `skinObject` (else the default grade's), its
/// `DetermineConditionalModelState`, a `Refresh` (colliders) when anything changed, the neighbours
/// refreshed on a new skin, a network update on a new state.
/// port: BuildingBlock.ChangeSkin(GameObjectRef)
#[crate::probe::hit]
fn change_skin(world: &mut World, e: Entity, force: bool) {
    let Some(b) = world.get::<Block>(e).copied() else {
        return;
    };
    let Some((skin_id, models)) = skin_object(world, e, b.grade, b.skin) else {
        return;
    };
    let last = world.get::<Skin>(e).copied();
    let new_skin = last.is_none_or(|l| l.grade != b.grade || l.skin != b.skin);
    let state = conditional_env::apply(world, e, skin_id, models.as_deref().map(Vec::as_slice));
    let new_state = last.map_or(0, |l| l.model_state) != state;
    world.entity_mut(e).insert(Skin { grade: b.grade, skin: b.skin, model_state: state });
    if new_skin || new_state || force {
        rebuild_colliders(world, e, skin_id, models.as_deref().map(Vec::as_slice), state);
    }
    if new_skin {
        refresh_neighbours(world, e, true);
    }
    if new_state {
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// `SetConditionalModel(currentSkin.DetermineConditionalModelState(this))`: the colliders and `lastModelState`
/// stay the old state's until the next UpdateSkin.
pub fn redetermine(world: &mut World, e: Entity) {
    let Some(s) = world.get::<Skin>(e).copied() else { return };
    let Some((skin_id, models)) = skin_object(world, e, s.grade, s.skin) else { return };
    conditional_env::apply(world, e, skin_id, models.as_deref().map(Vec::as_slice));
}

/// The prefab id of `e`'s skin object at this grade, and its conditional models.
fn skin_object(world: &World, e: Entity, grade: i32, skin: u64) -> Option<(u32, Option<Arc<Vec<defs::Model>>>)> {
    let c = &world.get::<Placed>(e)?.construction;
    let path = c
        .grade(grade, skin)
        .and_then(|g| g.skin_prefab.as_deref())
        .or_else(|| c.default_grade().and_then(|g| g.skin_prefab.as_deref()))?;
    let id = world.resource::<StringPool>().get(path);
    let models = world.get_resource::<super::BuildingDefs>().and_then(|d| d.conditional.0.get(&id).cloned());
    Some((id, models))
}

/// The prefabs `e`'s current skin consists of, each at its pose under the block (as [`instantiate`] places them);
/// `None` without a skin.
#[cfg(feature = "physx")]
pub fn models(world: &World, e: Entity) -> Option<Vec<(u32, rsf_physics::Vec3, rsf_physics::Quat)>> {
    let s = world.get::<Skin>(e)?;
    let (skin_id, models) = skin_object(world, e, s.grade, s.skin)?;
    let own = std::iter::once((skin_id, rsf_physics::Vec3::ZERO, rsf_physics::Quat::IDENTITY));
    let set = models.iter().flat_map(|m| m.iter().enumerate().take(64)).filter(|(i, m)| s.model_state & (1 << i) != 0 && m.on_server);
    Some(own.chain(set.map(|(_, m)| (m.prefab_id, m.position, m.rotation))).collect())
}

/// The colliders of `e`'s current skin where it stands (a moved block's); false without a skin.
pub fn add_colliders(world: &mut World, e: Entity) -> bool {
    let Some(s) = world.get::<Skin>(e).copied() else {
        return false;
    };
    let Some((skin_id, models)) = skin_object(world, e, s.grade, s.skin) else {
        return false;
    };
    instantiate(world, e, skin_id, models.as_deref().map(Vec::as_slice), s.model_state);
    true
}

fn rebuild_colliders(world: &mut World, e: Entity, skin_id: u32, models: Option<&[defs::Model]>, state: u64) {
    remove_colliders(world, e);
    instantiate(world, e, skin_id, models, state);
}

/// The skin's colliders plus every set model's that exists on the server
/// (`ConditionalModel.InstantiateSkin`: `onServer`, at its pose under the block).
fn instantiate(world: &mut World, e: Entity, skin_id: u32, models: Option<&[defs::Model]>, state: u64) {
    let (Some(phys), Some(net), Some(tf)) = (
        world.get_resource::<Physics>().cloned(),
        world.get::<Networkable>(e).cloned(),
        world.get::<Transform>(e).copied(),
    ) else {
        return;
    };
    let (pos, rot) = (rsf_physics::Vec3::from(tf.position), instantiate_rotation(world, e));
    let mut parts = Vec::new();
    phys.library.instantiate(skin_id, pos, rot, rsf_physics::Vec3::ONE, owner(net.id), &mut parts);
    for (i, m) in models.unwrap_or_default().iter().enumerate().take(64) {
        if state & (1 << i) != 0 && m.on_server {
            let (p, r) = (pos + rot.rotate(m.position), rsf_physics::math::unity::mul_hierarchy(rot, m.rotation));
            phys.library.instantiate(m.prefab_id, p, r, rsf_physics::Vec3::ONE, owner(net.id), &mut parts);
        }
    }
    let handles: Vec<_> = parts.into_iter().map(|p| phys.world.add_dynamic(p)).collect();
    if !handles.is_empty() {
        world.entity_mut(e).insert(EntityColliders(handles));
    }
}

/// port: BuildingBlock.RefreshNeighbours — every linked block re-skins: at once while a save
/// loads, else through the queue.
#[crate::probe::hit]
pub fn refresh_neighbours(world: &mut World, e: Entity, link_to_neighbours: bool) {
    entity_links(world, e, link_to_neighbours);
    let neighbours = linked_blocks(world, e);
    if world.contains_resource::<LoadingSave>() {
        for n in neighbours {
            update_skin(world, n, true);
        }
    } else if let Some(mut q) = world.get_resource_mut::<SkinQueue>() {
        neighbours.into_iter().for_each(|n| q.add(n));
    }
}

fn linked_blocks(world: &World, e: Entity) -> Vec<Entity> {
    let Some(l) = world.get::<Links>(e) else {
        return Vec::new();
    };
    l.links
        .iter()
        .flat_map(|link| link.connections.iter().map(|&(o, _)| o))
        .filter(|&o| world.get::<Block>(o).is_some())
        .collect()
}

/// port: BuildingBlock.DestroyShared's `RefreshNeighbours(false)`, from the links' removal hook
/// (before they are freed).
#[crate::probe::hit]
pub fn queue_neighbours_on_destroy(world: &mut DeferredWorld, e: Entity) {
    if world.get::<Block>(e).is_none() {
        return;
    }
    let neighbours = linked_blocks(world, e);
    if let Some(mut q) = world.get_resource_mut::<SkinQueue>() {
        neighbours.into_iter().for_each(|n| q.add(n));
    }
}

/// port: SaveRestore.InitializeEntityConditionals — after the post-load links and supports, every
/// block re-skins with force, now linked: a restored block's skin ran while its links were unlinked.
/// `only`: as `stability::init_restored`'s.
#[crate::probe::hit]
pub fn init_restored_conditionals(world: &mut World, only: Option<&[Entity]>) {
    let mut es: Vec<(u64, Entity)> = world
        .query_filtered::<(Entity, &Networkable), With<Block>>()
        .iter(world)
        .filter(|(e, _)| only.is_none_or(|o| o.contains(e)))
        .map(|(e, n)| (n.id.0, e))
        .collect();
    es.sort_unstable();
    // a live window's save (regress, the vector bench) was skinned live: vanilla never ran this boot pass on it
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    // Vanilla walks serverEntities (registration order); order-free: no ModelConditionTest reads a neighbour's modelState.
    for (_, e) in es {
        if live {
            relink_skin(world, e);
        } else {
            update_skin(world, e, true);
        }
    }
}

/// A live save's block skinned again now its links are linked, to the state vanilla had live: an
/// unchanged state keeps its colliders and nothing is stamped (`timePlaced` is the live one).
fn relink_skin(world: &mut World, e: Entity) {
    change_skin(world, e, false);
}

/// port: ServerBuildingManager.Cycle's `updateSkinQueueServer.RunQueue` — each queued block that
/// still exists (`ShouldAdd`: IsValid) re-skins with force.
#[crate::probe::hit]
pub fn run_skin_queue(world: &mut World) {
    loop {
        let Some(e) = world.get_resource_mut::<SkinQueue>().and_then(|mut q| {
            let e = q.queue.pop_front()?;
            q.queued.remove(&e);
            Some(e)
        }) else {
            return;
        };
        if world.get_entity(e).is_ok() && world.get::<Networkable>(e).is_some() {
            update_skin(world, e, true);
        }
    }
}
