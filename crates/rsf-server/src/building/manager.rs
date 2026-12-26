//! `ServerBuildingManager`: building ids, which decay entities belong to which building, and the
//! merge/split rules over building socket connections (W3's `Links`; `CornerSocket`s do not
//! connect buildings). Cupboards and decay ticks: `crate::privilege`.

use std::collections::{BTreeMap, VecDeque};

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;

use super::block::{Block, Decay};
use crate::entity::NetworkDirty;
use crate::stability::Links;

#[derive(Resource, Debug, Default)]
pub struct BuildingManager {
    /// `maxBuildingID`.
    pub max_id: u32,
    /// `buildingDictionary`: each building's `decayEntities` in insertion order (`ListHashSet`).
    pub buildings: BTreeMap<u32, Vec<Entity>>,
    /// `RoomOcclusionManager.PortalStateVersion`; kept here because a new resource reorders queries.
    pub portal_state_version: i32,
    /// `decayEntities`: the decay entities in no building.
    pub loose: super::world_list::WorldList,
}

impl BuildingManager {
    /// port: ServerBuildingManager.NewBuildingID
    #[crate::probe::hit]
    pub fn new_building_id(&mut self) -> u32 {
        self.max_id += 1;
        self.max_id
    }

    /// port: BuildingManager.Add
    #[crate::probe::hit]
    fn add(&mut self, id: u32, e: Entity) {
        if id == 0 {
            return self.loose.add(e);
        }
        let list = self.buildings.entry(id).or_default();
        if !list.contains(&e) {
            list.push(e);
        }
    }

    /// port: BuildingManager.Remove — an emptied building is disposed.
    #[crate::probe::hit]
    fn remove(&mut self, id: u32, e: Entity) {
        if id == 0 {
            return self.loose.remove(e);
        }
        if let Some(list) = self.buildings.get_mut(&id) {
            if let Some(i) = list.iter().position(|&x| x == e) {
                list.swap_remove(i);
            }
            if list.is_empty() {
                self.buildings.remove(&id);
            }
        }
    }

    pub fn members(&self, id: u32) -> &[Entity] {
        self.buildings.get(&id).map_or(&[], Vec::as_slice)
    }
}

/// port: DecayEntity.AttachToBuilding(uint) — leave the old building, join `id`, network update.
#[crate::probe::hit(vector = super::upgrade_vector::attach_to_building)]
pub fn attach_to_building(world: &mut World, e: Entity, id: u32) {
    let old = world.get::<Decay>(e).map_or(0, |d| d.building_id);
    let mut m = world.get_resource_or_init::<BuildingManager>();
    m.remove(old, e);
    m.add(id, e);
    if let Some(mut d) = world.get_mut::<Decay>(e) {
        d.building_id = id;
    }
    world.entity_mut(e).insert(NetworkDirty);
    crate::privilege::cupboard::building_dirty(world, old);
    crate::privilege::cupboard::building_dirty(world, id);
}

/// The virtual `AttachToBuilding(DecayEntity)`.
pub fn attach_to(world: &mut World, e: Entity, other: Option<Entity>) {
    if world.get::<Block>(e).is_some() {
        attach_block(world, e, other);
    } else {
        attach_decay_entity(world, e, other);
    }
}

fn building_of(world: &World, other: Option<Entity>) -> Option<u32> {
    other.and_then(|o| world.get::<Decay>(o)).map(|d| d.building_id)
}

/// port: BuildingBlock.AttachToBuilding(DecayEntity) — joins another block's building or starts a new one.
#[crate::probe::hit]
fn attach_block(world: &mut World, e: Entity, other: Option<Entity>) {
    let other_is_block = other.is_some_and(|o| world.get::<Block>(o).is_some());
    let id = match building_of(world, other).filter(|_| other_is_block) {
        Some(id) => id,
        None => world.get_resource_or_init::<BuildingManager>().new_building_id(),
    };
    attach_to_building(world, e, id);
    if other_is_block {
        check_merge(world, e);
    }
}

/// port: DecayEntity.AttachToBuilding(DecayEntity) — joins the target's building, else the nearest block's.
#[crate::probe::hit]
fn attach_decay_entity(world: &mut World, e: Entity, other: Option<Entity>) {
    if let Some(id) = building_of(world, other) {
        attach_to_building(world, e, id);
        check_merge(world, e);
    } else if let Some(b) = nearby_building_block(world, e) {
        let id = world.get::<Decay>(b).map_or(0, |d| d.building_id);
        attach_to_building(world, e, id);
    }
}

/// port: DecayEntity.GetNearbyBuildingBlock — the block nearest the pivot within 1.5 m (a
/// non-grounded one counts 1 m² farther); a high wall's (`Upkeep.highWall`) is the oldest within 16 m.
#[crate::probe::port(this = e)]
pub fn nearby_building_block(world: &World, e: Entity) -> Option<Entity> {
    let pivot = crate::entity::bounds::position(world, e)?;
    let phys = world.get_resource::<crate::physics::Physics>()?;
    if crate::privilege::upkeep::upkeep_of(world, e).is_some_and(|u| u.high_wall) {
        return super::vis::entities(world, phys, pivot, 16.0, 136_314_880)
            .into_iter()
            .filter(|&b| world.get::<Block>(b).is_some())
            .min_by_key(|&b| world.get::<crate::entity::Networkable>(b).map_or(0, |n| n.id.0));
    }
    let mut best: Option<(f32, Entity)> = None;
    for b in super::vis::entities(world, phys, pivot, 1.5, 136_314_880) {
        if world.get::<Block>(b).is_none() || b == e {
            continue;
        }
        let p = crate::entity::bounds::closest_point(world, b, pivot);
        let mut d = crate::math::unity::sqr_magnitude(p - pivot);
        if !world
            .get::<super::Placed>(b)
            .is_some_and(|p| p.construction.grounded)
        {
            d += 1.0;
        }
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, b));
        }
    }
    best.map(|(_, b)| b)
}

/// The building-connecting neighbours of `e` (`EntityLinkMessage(onlyBuildingConnections)`),
/// linking it first (`GetEntityLinks`).
fn building_neighbours(world: &mut World, e: Entity) -> Vec<Entity> {
    crate::stability::links::entity_links(world, e, true);
    let Some(l) = world.get::<Links>(e) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (i, link) in l.links.iter().enumerate() {
        if !l.def.sockets[i].connects_buildings() {
            continue;
        }
        out.extend(link.connections.iter().map(|&(o, _)| o));
    }
    out
}

/// port: ServerBuildingManager.CheckMerge — every connected block of another building brings
/// that whole building over (`Merge`).
#[crate::probe::hit]
pub fn check_merge(world: &mut World, e: Entity) {
    let _p = crate::probe::call(world, "ServerBuildingManager.CheckMerge", |w| crate::probe::Site {
        ent: None,
        user: None,
        v: vec![("ent", crate::probe::V::ent(w, e))],
    });
    let Some(id) = world
        .get::<Decay>(e)
        .map(|d| d.building_id)
        .filter(|&i| i != 0)
    else {
        return;
    };
    for o in building_neighbours(world, e) {
        if world.get::<Block>(o).is_none() {
            continue;
        }
        let other = world.get::<Decay>(o).map_or(0, |d| d.building_id);
        if other == id || other == 0 {
            continue;
        }
        let members = world.resource::<BuildingManager>().members(other).to_vec();
        for m in members {
            attach_to_building(world, m, id);
        }
    }
}

/// port: DecayEntity.ServerInit's `CheckMerge` — every decay entity spawned outside a save load,
/// whatever spawned it; run last in `lifecycle::server_init`, once its links exist.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if world.contains_resource::<crate::stability::LoadingSave>() {
        return;
    }
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else {
        return;
    };
    if world
        .get_resource::<crate::truth::Prefabs>()
        .and_then(|p| p.get(prefab))
        .is_some_and(|p| p.is("DecayEntity"))
    {
        check_merge(world, e);
    }
}

/// `EntityLinkBroadcast(onlyBuildingConnections)` from `start`: every entity reached, in BFS order.
fn broadcast(world: &mut World, start: Entity) -> Vec<Entity> {
    let mut seen = vec![start];
    let mut queue = VecDeque::from([start]);
    while let Some(e) = queue.pop_front() {
        for o in building_neighbours(world, e) {
            if !seen.contains(&o) {
                seen.push(o);
                queue.push_back(o);
            }
        }
    }
    seen
}

/// port: ServerBuildingManager.CheckSplit — after a member left: when the blocks no
/// longer all connect, each connected group gets a new id; other decay entities join the
/// nearest block's building (or none).
/// port: ServerBuildingManager.Split
#[crate::probe::hit]
pub fn check_split(world: &mut World, id: u32) {
    let blocks = |w: &World| -> Vec<Entity> {
        w.resource::<BuildingManager>()
            .members(id)
            .iter()
            .copied()
            .filter(|&e| w.get::<Block>(e).is_some())
            .collect()
    };
    let first = blocks(world);
    let Some(&start) = first.first() else {
        return;
    };
    let reached = broadcast(world, start);
    if first.iter().all(|b| reached.contains(b)) {
        return;
    }
    while let Some(&b) = blocks(world).first() {
        let new_id = world.resource_mut::<BuildingManager>().new_building_id();
        for e in broadcast(world, b) {
            if world.get::<Block>(e).is_some() {
                attach_to_building(world, e, new_id);
            }
        }
    }
    let rest = world.resource::<BuildingManager>().members(id).to_vec();
    for e in rest {
        let to = nearby_building_block(world, e)
            .and_then(|b| world.get::<Decay>(b))
            .map_or(0, |d| d.building_id);
        attach_to_building(world, e, to);
    }
}

/// `DecayEntity.DoServerDestroy`: `BuildingManager.Remove` + `CheckSplit` (run once the
/// despawn, and W3's link removal, are done).
pub fn on_decay_removed(mut world: DeferredWorld, ctx: bevy_ecs::lifecycle::HookContext) {
    let Some(id) = world.get::<Decay>(ctx.entity).map(|d| d.building_id) else {
        return;
    };
    if let Some(mut m) = world.get_resource_mut::<BuildingManager>() {
        m.remove(id, ctx.entity);
    }
    if id != 0 {
        world.commands().queue(move |w: &mut World| {
            crate::privilege::cupboard::building_dirty(w, id);
            check_split(w, id)
        });
    }
}

/// `IsOccupied(socket)` of a placed entity's socket `i` (W3's link graph).
pub fn is_occupied(world: &World, e: Entity, i: usize) -> bool {
    world
        .get::<Links>(e)
        .is_some_and(|l| i < l.links.len() && l.is_occupied(i))
}
