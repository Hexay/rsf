//! Entity colliders (`EntityColliders`) as PhysX actors from spawn to kill, moved with their
//! entities, in vanilla's creation order: on the first sync (the boot save loading)
//! `load_order`'s file order, afterwards net id order (a live spawn's net id is its spawn order).
//! Kills release in net id order too (RigidSim IDs, docs/physics/PHYSICS.md). A prefab without a
//! Rigidbody is one static per collider; one with a root Rigidbody is one kinematic actor holding
//! all its colliders. Bodies' own entities are skipped. A save load first releases the map statics of
//! each map-nested entity the save respawns (`ColliderLibrary::pair_saved`), as `ClearMapEntities` does.

use std::sync::Arc;

use bevy_ecs::entity::{EntityHashMap, EntityHashSet};
use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};
use rsf_physx::dropped::{body_parts, body_shapes};

use super::cells::{Cells, MARCHED, Parts, part_actor};
use super::{PhysxBody, Scene};
use crate::building::skin::Skin;
use crate::deployable::signs::sculpture_mesh::{Marched, marched};
use crate::entity::colliders::{EntityColliders, EntityTriggers};
use crate::entity::nested_colliders::held;
use crate::entity::{Networkable, Transform};
use crate::vehicle::mlrs::colliders::{Turn, turn};

mod owner;
pub(super) use owner::{Owned, owner, owner_uid};

pub(super) enum Actor {
    /// One static per kept part, by part index.
    Statics(Vec<(usize, u32)>),
    Kinematic(u32),
    /// Shapes of a car's Rigidbody: the simulated car's actor, or (TODO(exact)) a resting car's compound.
    None,
}

/// An entity's placed position, rotation (euler), net id and actors.
pub(super) struct Placed {
    pos: Vec3,
    rot: Vec3,
    uid: u64,
    actor: Actor,
    /// `nested_colliders::held` as it was placed. TODO(exact): a kinematic actor keeps a later killed nested entity's shapes.
    held: Option<usize>,
    /// The sculpture's block it has. TODO(exact): a kinematic actor keeps the block of its first placement.
    marched: Option<Arc<Marched>>,
    skin: Option<Skin>,
    turn: Option<Turn>,
}

fn same_block(a: Option<&Arc<Marched>>, b: Option<&Arc<Marched>>) -> bool {
    a.map(Arc::as_ptr) == b.map(Arc::as_ptr)
}

fn pose7(p: Vec3, q: Quat) -> [f32; 7] {
    [p.x, p.y, p.z, q.x, q.y, q.z, q.w]
}

fn remove(px: &mut rsf_physx::World, actor: Actor) {
    match actor {
        Actor::Statics(ids) => ids.into_iter().for_each(|(_, id)| px.remove_static(id)),
        Actor::Kinematic(id) => px.remove_dynamic(id),
        Actor::None => {}
    }
}

impl Cells {
    pub(super) fn kinematic_of(&self, e: Entity) -> Option<u32> {
        self.entities.get(&e).and_then(|p| if let Actor::Kinematic(id) = p.actor { Some(id) } else { None })
    }

    /// A Rigidbody prefab's parts on a layer in `row` as one actor's parts at `pos`, `q`; None: no part kept.
    pub(super) fn compound(&self, what: &Parts, (pos, q, scale): (Vec3, Quat, Vec3), row: u32) -> Option<Vec<rsf_physx::statics::StaticActor>> {
        let all = what.placed(&self.library, Vec3::ZERO, Quat::IDENTITY, scale);
        let (parts, trigger): (Vec<_>, Vec<_>) = all.into_iter().filter(|(_, pp, t)| part_actor(row, pp, *t).is_some()).map(|(_, pp, t)| (pp, t)).unzip();
        if parts.is_empty() {
            return None;
        }
        let mut actors = body_parts(&parts, [pos.x, pos.y, pos.z], [q.x, q.y, q.z, q.w], 0);
        for ((a, pp), t) in actors.iter_mut().zip(&parts).zip(trigger) {
            a.shape.layer = u32::from(pp.part.layer);
            a.shape.trigger = u32::from(t);
        }
        Some(actors)
    }

    /// `e`'s kinematic actor: its prefab's kept parts as one compound at `pos`, `q`.
    fn kinematic(&mut self, px: &mut rsf_physx::World, what: &Parts, (pos, q, scale): (Vec3, Quat, Vec3)) -> Actor {
        let prefab = what.prefab;
        let Some(parts) = self.compound(what, (pos, q, scale), self.kept_layers) else { return Actor::None };
        match px.add_dynamic(pose7(pos, q), &body_shapes(&parts), &rsf_physx::Body::kinematic()) {
            Ok(id) => Actor::Kinematic(id),
            Err(err) => {
                if self.failed.insert(prefab) {
                    tracing::warn!("physx: kinematic prefab {prefab} at {pos:?}: {err}");
                }
                Actor::None
            }
        }
    }

    /// The static with the block `e` had goes, one with the block it has now comes.
    fn swap_block(&mut self, px: &mut rsf_physx::World, e: Entity, what: &Parts, at: (Vec3, Quat, Vec3)) {
        let block = self.statics(px, what, at, |k| k == MARCHED);
        let Some(old) = self.entities.get_mut(&e) else { return };
        old.marched = what.marched.clone();
        if let Actor::Statics(ids) = &mut old.actor {
            ids.extract_if(.., |x| x.0 == MARCHED).for_each(|(_, id)| px.remove_static(id));
            ids.extend(block);
        }
    }

    fn statics(&mut self, px: &mut rsf_physx::World, what: &Parts, (pos, q, scale): (Vec3, Quat, Vec3), wanted: impl Fn(usize) -> bool) -> Vec<(usize, u32)> {
        let (row, prefab) = (self.kept_layers, what.prefab);
        let mut ids = Vec::new();
        for (k, pp, t) in what.placed(&self.library, pos, q, scale).iter().filter(|p| wanted(p.0)) {
            let Some(a) = part_actor(row, pp, *t) else { continue };
            match px.add_static(a.pose, &[a.shape()]) {
                Ok(id) => ids.push((*k, id)),
                Err(err) if self.failed.insert(prefab) => tracing::warn!("physx: entity prefab {prefab} at {pos:?}, part {:?}: {err}", pp.geom.aabb()),
                Err(_) => {}
            }
        }
        ids
    }

    /// `e` at its new transform: each actor's `setGlobalPose`, as Unity syncs a moved collider (no
    /// wake), when the same parts are placed; else rebuilt. `kind`: its actor on first placement.
    fn place(&mut self, px: &mut rsf_physx::World, e: Entity, what: &Parts, (pos, rot, uid): (Vec3, Vec3, u64), (q, scale): (Quat, Vec3), kind: Kind) {
        let (row, held) = (self.kept_layers, what.held);
        if self.entities.get(&e).is_some_and(|p| matches!(p.actor, Actor::Statics(_)) && !same_block(p.marched.as_ref(), what.marched.as_ref())) {
            self.swap_block(px, e, what, (pos, q, scale));
        }
        if let Some(old) = self.entities.get_mut(&e) {
            match &mut old.actor {
                Actor::Kinematic(id) => px.set_body_pose(*id, pose7(pos, q), false),
                Actor::None => {}
                Actor::Statics(ids) => {
                    let parts = what.placed(&self.library, pos, q, scale);
                    // a nested entity that died takes its own colliders only
                    let (stay, gone): (Vec<_>, Vec<_>) = ids.iter().partition(|x| parts.iter().any(|p| p.0 == x.0));
                    gone.into_iter().for_each(|(_, id)| px.remove_static(id));
                    *ids = stay;
                    let at = |k: usize| parts.iter().find(|p| p.0 == k).filter(|(_, pp, t)| part_actor(row, pp, *t).is_some());
                    if old.skin != what.skin || !ids.iter().all(|&(k, _)| at(k).is_some()) {
                        if let Some(old) = self.entities.remove(&e) {
                            remove(px, old.actor);
                        }
                        let actor = Actor::Statics(self.statics(px, what, (pos, q, scale), |_| true));
                        self.entities.insert(e, Placed { pos, rot, uid, actor, held, marched: what.marched.clone(), skin: what.skin, turn: what.turn });
                        return;
                    }
                    for (id, (_, pp, _)) in ids.iter().filter_map(|&(k, id)| Some((id, at(k)?))) {
                        px.set_static_pose(id, rsf_physx::statics::pose(pp));
                    }
                }
            }
            (old.pos, old.rot, old.held, old.turn) = (pos, rot, held, what.turn);
            return;
        }
        let actor = match kind {
            Kind::Statics => Actor::Statics(self.statics(px, what, (pos, q, scale), |_| true)),
            Kind::Kinematic => self.kinematic(px, what, (pos, q, scale)),
            Kind::None => Actor::None,
        };
        tracing::debug!(target: "physx_trace", "entity {e:?} prefab {} at {pos:?} rot {rot:?}: {}", what.prefab, match &actor {
            Actor::Statics(ids) => format!("{} statics", ids.len()),
            Actor::Kinematic(id) => format!("kinematic {id} rid {:?}", px.rigid_id(*id, false)),
            Actor::None => "none".into(),
        });
        self.entities.insert(e, Placed { pos, rot, uid, actor, held, marched: what.marched.clone(), skin: what.skin, turn: what.turn });
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Statics,
    Kinematic,
    None,
}

/// What vanilla makes of `e`'s colliders: a Rigidbody prefab is a kinematic actor (a simulated one
/// is a body: `kinds`, skipped here; TODO(exact): the cars, step 4); under a simulated car or boat
/// without its own Rigidbody, that body's.
fn kind(world: &World, s: &Scene, boats: &EntityHashSet, e: Entity, prefab: u32) -> Kind {
    let car = crate::vehicle::car_body_live::car_above(world, e);
    if in_simulated_car(s, car) || super::boat::carried(world, boats, e) || super::rides::is_ride(world, e) {
        return Kind::None;
    }
    let body = world.get_resource::<crate::truth::Prefabs>().and_then(|p| p.get(prefab)).is_some_and(|p| p.components.root_body().is_some());
    match (body, car) {
        (true, _) => Kind::Kinematic,
        (false, Some(_)) => Kind::None,
        (false, None) => Kind::Statics,
    }
}

fn in_simulated_car(s: &Scene, car: Option<Entity>) -> bool {
    car.is_some_and(|c| s.cars.iter().any(|sc| sc.e == c))
}

/// See the module doc.
pub fn sync_entities(world: &mut World) {
    // a sphere body (`ItemBody`: a crate, a fireball) is a Rigidbody in vanilla, simulated by ours
    // a trigger-only prefab (every BushEntity) has EntityTriggers and no EntityColliders
    let mut q = world.query_filtered::<(Entity, &Networkable, &Transform), (Or<(With<EntityColliders>, With<EntityTriggers>)>, Without<PhysxBody>, Without<crate::item_physics::ItemBody>)>();
    let mut seen: Vec<(Entity, u32, Vec3, Vec3, u64)> = q.iter(world).map(|(e, n, t)| (e, n.prefab_id, t.position.into(), t.rotation.into(), n.id.0)).collect();
    let Some(first) = world.get_non_send::<Scene>().map(|s| !s.cells.synced) else { return };
    let saved = (first && world.contains_resource::<crate::entity::map_entities::MapEntityBase>()).then(|| crate::physics::map_entities::saved_entities(world));
    if first {
        let rank: EntityHashMap<usize> = crate::vehicle::attached_modules::load_order(world).into_iter().enumerate().map(|(i, e)| (e, i)).collect();
        seen.sort_by_key(|x| (rank.get(&x.0).copied().unwrap_or(usize::MAX), x.4));
    } else {
        seen.sort_unstable_by_key(|x| (x.4, x.0));
    }
    // (index into seen, world rotation, scale, kind) of each entity new or moved since its placement
    let mut todo = Vec::new();
    let mut taken = Vec::new();
    let boats = super::boat::bodies(world);
    {
        let Some(s) = world.get_non_send::<Scene>() else { return };
        let same_colliders = |p: &Placed, e: Entity| {
            p.skin.as_ref() == world.get::<Skin>(e)
                && (p.held.is_none() || p.held == held(world, e))
                && (p.turn.is_none() || p.turn == turn(world, e))
                && (!matches!(p.actor, Actor::Statics(_)) || same_block(p.marched.as_ref(), marched(world, e).as_ref()))
        };
        let same = |x: &(Entity, u32, Vec3, Vec3, u64)| s.cells.entities.get(&x.0).is_some_and(|p| p.pos == x.2 && p.rot == x.3 && same_colliders(p, x.0));
        // a car that started simulating takes its hierarchy's kinematic actors into its own
        if !s.cars.is_empty() {
            for (e, p) in &s.cells.entities {
                if matches!(p.actor, Actor::Kinematic(_)) && in_simulated_car(s, crate::vehicle::car_body_live::car_above(world, *e)) {
                    taken.push(*e);
                }
            }
        }
        // a boat body's children: their actors would sit inside it (TODO(exact): vanilla's are its shapes)
        if !boats.is_empty() {
            for (e, p) in &s.cells.entities {
                if !matches!(p.actor, Actor::None) && super::boat::carried(world, &boats, *e) {
                    taken.push(*e);
                }
            }
        }
        for (i, x) in seen.iter_mut().enumerate() {
            let child = world.get::<crate::entity::child_colliders::BodyChild>(x.0).is_some();
            if !child && same(x) {
                continue;
            }
            let (pos, q) = crate::entity::child_colliders::pose(world, x.0);
            if child {
                // a body child's Transform is parent-local: key it by its world pose
                (x.2, x.3) = (pos, rsf_physics::v3(q.x, q.y, q.z));
                if same(x) {
                    continue;
                }
            }
            let k = if s.cells.entities.contains_key(&x.0) { Kind::None } else { kind(world, s, &boats, x.0, x.1) };
            todo.push((i, q, crate::entity::bounds::scale_of(world, x.0), k, Parts::of(world, x.0, x.1)));
        }
    }
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let Scene { world: px, cells: c, .. } = &mut *s;
    c.synced = true;
    if let Some(saved) = saved {
        let nested: Vec<_> = c.map_entities.iter().map(|(_, n, _)| n.clone()).collect();
        let pairs = c.library.pair_saved(&nested, &saved);
        let mut report = rsf_physics::library::PairReport::default();
        // TODO(exact): ClearMapEntities kills in reverse FindObjectsByType order, taken as map order
        for ((placement, n, ids), pair) in c.map_entities.drain(..).zip(pairs).rev() {
            if pair.is_some() {
                ids.into_iter().rev().for_each(|id| px.remove_static(id));
            }
            report.add(placement, &n, pair, &saved);
        }
        crate::physics::map_entities::log_pairing("physx", &report, &saved);
    }
    for e in taken {
        if let Some(p) = c.entities.get_mut(&e) {
            remove(px, std::mem::replace(&mut p.actor, Actor::None));
        }
    }
    for (i, q, scale, k, what) in todo {
        let (e, _, pos, rot, uid) = seen[i];
        c.place(px, e, &what, (pos, rot, uid), (q, scale), k);
    }
    if first {
        // compare: the vanilla census's `pool` line (tools/tap/src/PxCensusTap.cs)
        let p = px.rigid_pool(1 << 17);
        tracing::debug!(target: "physx_trace", "boot pool current {} free {} pending {}", p.current.saturating_sub(rsf_physx::ids::UNFORCED_BASE), p.free.len(), p.pending);
    }
    let alive: EntityHashSet = seen.iter().map(|x| x.0).collect();
    let mut gone: Vec<(u64, Entity)> = c.entities.iter().filter(|&(e, _)| !alive.contains(e)).map(|(e, p)| (p.uid, *e)).collect();
    gone.sort_unstable();
    for (_, e) in gone {
        if let Some(p) = c.entities.remove(&e) {
            remove(px, p.actor);
        }
    }
}
