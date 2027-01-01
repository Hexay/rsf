//! `StabilityEntity.stabilityCheckQueue` / `updateSurroundingsQueue` (ObjectWorkQueue: FIFO, an
//! item queued at most once until it runs) and `ServerBuildingManager.Cycle`, which runs both
//! once per frame.

use std::collections::{HashSet, VecDeque};

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use rsf_physics::vanilla::Bounds;
use rsf_physics::{Aabb, Vec3, v3};

use super::check::Stability;
use crate::building::wallpaper::loss::stability_check;
use crate::config::ServerConfig;
use crate::entity::Networkable;
use crate::entity::bounds::world_bounds;

/// Jobs per `RunQueue` before the rest waits a frame. Vanilla stops on wall time (9 ms / 3 ms);
/// a deterministic sim cannot, and real bases never come near this many jobs in one frame.
pub const MAX_JOBS_PER_RUN: usize = 100_000;

/// Both queues.
#[derive(Resource, Debug, Default)]
pub struct StabilityQueues {
    check: VecDeque<Entity>,
    check_set: HashSet<Entity>,
    surroundings: VecDeque<Bounds>,
    surroundings_set: HashSet<[u32; 6]>,
}

fn key(b: &Bounds) -> [u32; 6] {
    let (c, e) = (b.center, b.extents);
    [c.x, c.y, c.z, e.x, e.y, e.z].map(f32::to_bits)
}

impl StabilityQueues {
    /// port: ObjectWorkQueue.Add (StabilityCheckWorkQueue)
    #[crate::probe::hit]
    pub fn add_check(&mut self, e: Entity) {
        if self.check_set.insert(e) {
            self.check.push_back(e);
        }
    }

    /// port: ObjectWorkQueue.Add (UpdateSurroundingsQueue)
    #[crate::probe::hit]
    pub fn add_surroundings(&mut self, b: Bounds) {
        if self.surroundings_set.insert(key(&b)) {
            self.surroundings.push_back(b);
        }
    }

    pub fn check_len(&self) -> usize {
        self.check.len()
    }

    pub fn surroundings_len(&self) -> usize {
        self.surroundings.len()
    }

    fn pop_check(&mut self) -> Option<Entity> {
        let e = self.check.pop_front()?;
        self.check_set.remove(&e);
        Some(e)
    }

    fn pop_surroundings(&mut self) -> Option<Bounds> {
        let b = self.surroundings.pop_front()?;
        self.surroundings_set.remove(&key(&b));
        Some(b)
    }
}

/// port: ServerBuildingManager.Cycle — the stability then the surroundings `RunQueue`. Jobs a job
/// queues run in the same pass (vanilla's `while (queue.Count > 0)`).
#[crate::probe::hit]
pub fn cycle(world: &mut World) {
    let mut jobs = 0;
    while jobs < MAX_JOBS_PER_RUN {
        let Some(e) = world
            .get_resource_mut::<StabilityQueues>()
            .and_then(|mut q| q.pop_check())
        else {
            break;
        };
        jobs += 1;
        // port: StabilityEntity.StabilityCheckWorkQueue.RunJob — ShouldAdd again, then the check.
        if world.resource::<ServerConfig>().stability.enabled
            && world.get::<Networkable>(e).is_some()
        {
            stability_check(world, e);
        }
    }
    let mut jobs = 0;
    while jobs < MAX_JOBS_PER_RUN {
        let Some(b) = world
            .get_resource_mut::<StabilityQueues>()
            .and_then(|mut q| q.pop_surroundings())
        else {
            break;
        };
        jobs += 1;
        notify_neighbours(world, b);
    }
}

/// `NotifyNeighbours`' `Vis.Entities` layer mask.
const NEIGHBOUR_MASK: i32 = -2_010_478_334;

/// port: StabilityEntity.UpdateSurroundingsQueue.NotifyNeighbours — `OnPhysicsNeighbourChanged`
/// on every entity within `|extents| + 1` of the centre: a stability entity's `StabilityCheck`,
/// the others' `GroundWatch`, a player's `DelayedServerFall` (stability entities first; vanilla interleaves in overlap order).
#[crate::probe::hit]
pub fn notify_neighbours(world: &mut World, b: Bounds) {
    if !world.resource::<ServerConfig>().stability.enabled {
        return;
    }
    let radius = b.extents.length() + 1.0;
    let near = super::links::socketed_in_sphere(world, b.center, radius, None);
    for e in near {
        if world.get::<Stability>(e).is_some() {
            stability_check(world, e);
        }
    }
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else {
        return;
    };
    let others = crate::building::vis::entities(world, phys, b.center, radius, NEIGHBOUR_MASK);
    tracing::trace!(target: "rsf_server::building", "NotifyNeighbours {:?} r {radius}: {} entities", b.center, others.len());
    for e in others {
        if world.get_entity(e).is_ok() && world.get::<Stability>(e).is_none() {
            crate::building::ground_watch::on_physics_neighbour_changed(world, e);
            if world.get::<crate::entity::player::Player>(e).is_some() {
                crate::entity::player_triggers::on_physics_neighbour_changed(world, e);
            }
            #[cfg(feature = "physx")]
            crate::item_physics::physx::push::on_physics_neighbour_changed(world, e);
            // A GroundWatch kill: vanilla's later receivers run on a destroyed entity, sending nothing.
            if world.get::<crate::combat::hurt::Combat>(e).is_none_or(|c| !c.dead) && world.get_entity(e).is_ok() {
                crate::deployable::display::on_physics_neighbour_changed(world, e);
            }
        }
    }
}

/// `WorldSpaceBounds().ToBounds()`.
pub(crate) fn aabb_bounds(world: &World, e: Entity) -> Option<Bounds> {
    world_bounds(world, e).map(|obb| to_bounds(&obb))
}

/// port: OBB.ToBounds
#[crate::probe::hit]
pub(crate) fn to_bounds(obb: &rsf_physics::vanilla::Obb) -> Bounds {
    let (r, u, f) = (
        obb.right * obb.extents.x,
        obb.up * obb.extents.y,
        obb.forward * obb.extents.z,
    );
    let p = obb.position;
    let mut aabb = Aabb::new(p, p);
    for sx in [1.0, -1.0] {
        for sy in [1.0, -1.0] {
            for sz in [1.0, -1.0] {
                aabb = aabb.grow(p + u * sy + r * sx + f * sz);
            }
        }
    }
    let extents = (aabb.max - aabb.min) * 0.5;
    Bounds {
        center: aabb.min + extents,
        extents,
    }
}

/// port: StabilityEntity.UpdateSurroundingEntities — queue the world bounds for `NotifyNeighbours`.
/// Placement calls it after spawning a block (Planner.SpawnConstruction), as do grade changes
/// and rotations.
#[crate::probe::hit]
pub fn update_surrounding_entities(world: &mut World, e: Entity) {
    update_surrounding_entities_deferred(&mut DeferredWorld::from(world), e);
}

/// port: BaseCombatEntity.UpdateSurroundingsOnDestroy (`DestroyShared`) — an entity with `Links`
/// queues from its remove hook. Not modelled: a parent moving faster than √5 m/s notifies at once.
#[crate::probe::hit]
pub fn update_surroundings_on_destroy(world: &mut World, e: Entity) {
    if world.get::<super::Links>(e).is_none() && crate::combat::skeleton::is_combat_entity(world, e) {
        // vanilla's queue is static: a world without socketed entities still runs it
        world.get_resource_or_init::<StabilityQueues>();
        update_surrounding_entities(world, e);
    }
}

pub(super) fn update_surrounding_entities_deferred(world: &mut DeferredWorld, e: Entity) {
    let b = aabb_bounds(world, e).unwrap_or_else(|| {
        let p = super::links::pose(world, e).map_or(Vec3::ZERO, |p| p.position);
        Bounds {
            center: p,
            extents: v3(0.0, 0.0, 0.0),
        }
    });
    if let Some(mut q) = world.get_resource_mut::<StabilityQueues>() {
        q.add_surroundings(b);
    }
}
