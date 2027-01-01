//! The constraint ids vanilla's vehicles hold: PhysX solves an island's constraints by them, highest first, in blocks
//! of four, so every vehicle takes and frees its ids here as Unity's events do, simulated or not (rules and evidence:
//! research/vehicles/wheelcollider.md § Constraint ids). At the boot save's load the entities come in file order, their
//! children's colliders after all of them; later ones in net id order.
//! TODO(exact): a vehicle the truth lists no wheels for (BradleyAPC, Snowmobile) holds none, nor do BatteringRam,
//! MagnetCrane and Motorbike_Sidecar without `joints` in the truth.

use std::collections::HashMap;

use bevy_ecs::entity::{EntityHashMap, EntityHashSet};
use bevy_ecs::prelude::*;
use rsf_physx::constraint_pool::{AGGREGATE_SHAPES, ConstraintPool};
use rsf_vehicle::Kind;

use super::Scene;
use crate::entity::Networkable;
use crate::vehicle::conditionals::body_data::BodyShape;
use crate::vehicle::conditionals::data::ModuleData;
use crate::vehicle::engine::Engine;

/// A vehicle prefab's WheelColliders, those under a child Rigidbody of its own, and its joints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rig {
    pub wheels: usize,
    pub child_wheels: Vec<usize>,
    pub joints: usize,
    /// A ram's door builds before the ram, which then never holds the door's wheels.
    pub child_first: bool,
}

#[derive(Debug, Clone, Default)]
struct Held {
    uid: u64,
    rig: Rig,
    root: Vec<u32>,
    children: Vec<Vec<u32>>,
    joints: Vec<u32>,
    aggregate: bool,
}

#[derive(Default)]
pub struct WheelIds {
    pool: ConstraintPool,
    held: EntityHashMap<Held>,
    synced: bool,
}

impl WheelIds {
    /// Its activation: every wheel starts on the root's Rigidbody, a child Rigidbody then takes its own, and the
    /// joints come last.
    pub fn enter(&mut self, e: Entity, uid: u64, rig: Rig) {
        let own = rig.wheels - if rig.child_first { rig.child_wheels.iter().sum() } else { 0 };
        let before = (!rig.child_first).then(|| self.pool.build(own));
        let children = rig.child_wheels.iter().map(|&n| self.pool.build(n)).collect();
        let root = before.unwrap_or_else(|| self.pool.build(own));
        let joints = (0..rig.joints).map(|_| self.pool.draw()).collect();
        self.held.insert(e, Held { uid, rig, root, children, joints, aggregate: false });
    }

    /// A joint made while the server runs (a towing horse's).
    pub fn draw_joint(&mut self) -> u32 {
        self.pool.draw()
    }

    pub fn free_joint(&mut self, id: u32) {
        self.pool.release(&[id]);
    }

    pub fn leave(&mut self, e: Entity) {
        if let Some(h) = self.held.remove(&e) {
            self.pool.release(&[h.root, h.children.concat(), h.joints].concat());
        }
    }

    /// Its actor reached `AGGREGATE_SHAPES`; once only, as the aggregate stays.
    pub fn crossed(&mut self, e: Entity) {
        if let Some(h) = self.held.get_mut(&e).filter(|h| !h.aggregate) {
            h.aggregate = true;
            self.pool.reinsert(&mut h.root);
        }
    }

    /// Its scripts switched every wheel on or off: the last one off frees the vehicle, the first one on makes it anew.
    pub fn wheels(&mut self, e: Entity, on: bool) {
        let Some(h) = self.held.get_mut(&e).filter(|h| h.root.is_empty() == on && h.rig.wheels > 0) else { return };
        if on {
            h.root = self.pool.build(h.rig.wheels - h.rig.child_wheels.iter().sum::<usize>());
            h.children = h.rig.child_wheels.iter().map(|&n| self.pool.build(n)).collect();
        } else {
            self.pool.release(&std::mem::take(&mut h.root));
            self.pool.release(&std::mem::take(&mut h.children).concat());
        }
    }

    pub fn step_done(&mut self) {
        self.pool.step_done();
    }

    /// The ids of its root's blocks of four wheels; none while its wheels are off.
    pub fn root(&self, e: Entity) -> Option<&[u32]> {
        self.held.get(&e).map(|h| h.root.as_slice()).filter(|r| !r.is_empty())
    }

    /// The ids of each child Rigidbody's blocks; none while its wheels are off.
    pub fn children(&self, e: Entity) -> &[Vec<u32>] {
        self.held.get(&e).map_or(&[], |h| &h.children)
    }

    pub fn joints(&self, e: Entity) -> &[u32] {
        self.held.get(&e).map_or(&[], |h| &h.joints)
    }

    pub fn holds(&self, e: Entity) -> bool {
        self.held.contains_key(&e)
    }

    /// Every holder, in net id order.
    pub fn holders(&self) -> Vec<Entity> {
        let mut all: Vec<(u64, Entity)> = self.held.iter().map(|(e, h)| (h.uid, *e)).collect();
        all.sort_unstable();
        all.into_iter().map(|(_, e)| e).collect()
    }
}

/// None for a vehicle whose wheels or joints the truth doesn't list.
fn rig(d: &ModuleData, prefab: u32, has_sidecar: bool) -> Option<Rig> {
    let wheels = |p: &crate::vehicle::conditionals::body_data::BodyPrefab, under: &str| {
        p.colliders.iter().filter(|c| c.shape == BodyShape::Wheel && c.path.starts_with(under)).count()
    };
    if let Some(p) = d.bodies.get(&prefab) {
        return Some(Rig { wheels: wheels(p, ""), ..Rig::default() }).filter(|r| r.wheels > 0);
    }
    let r = d.rides.get(&prefab).filter(|r| r.joints.is_some() || !has_sidecar)?;
    let child_wheels = r.child_bodies.iter().map(|b| wheels(&r.prefab, &format!("{b}/"))).filter(|&n| n > 0).collect();
    Some(Rig { wheels: wheels(&r.prefab, ""), child_wheels, joints: r.joints.unwrap_or(0), child_first: false }).filter(|r| r.wheels > 0)
}

fn vehicles(world: &mut World) -> Vec<(u64, Entity, Rig)> {
    let mut q = world.query::<(Entity, &Networkable, &Engine)>();
    let Some(d) = world.get_resource::<ModuleData>() else { return Vec::new() };
    let has_sidecar = |e| crate::vehicle::car_px::fields(world, e).and_then(|f| f.bike).is_some_and(|b| b.has_sidecar);
    let rig = |e, prefab, kind| Some(Rig { child_first: kind == Kind::Ram, ..rig(d, prefab, has_sidecar(e) || kind == Kind::Ram)? });
    let held = world.get_non_send::<Scene>().map(|s| &s.wheel_ids.held);
    let known = |e| Some(held?.get(&e)?.rig.clone());
    let mut out: Vec<_> = q.iter(world).filter_map(|(e, n, en)| Some((n.id.0, e, known(e).or_else(|| rig(e, n.prefab_id, en.0.kind))?))).collect();
    out.sort_unstable_by_key(|v| v.0);
    out
}

/// The entity whose colliders bring `car` to `AGGREGATE_SHAPES`, attached in `rank`'s order; the car itself if its own do.
fn crossing(world: &World, car: Entity, rank: &HashMap<u64, usize>) -> Option<u64> {
    let own = world.get::<Networkable>(car)?.id.0;
    let body = &world.get::<Engine>(car)?.0.car.body;
    if body.owners.len() + body.detached.len() < AGGREGATE_SHAPES {
        return None;
    }
    let mut owners: Vec<u64> = body
        .owners
        .iter()
        .chain(body.detached.iter().map(|(_, o)| o))
        .filter_map(|w| Some(rsf_physics::rigid::shape_pose::owner(w)?.entity))
        .collect();
    owners.sort_by_key(|id| (*id != own, rank.get(id).copied().unwrap_or(usize::MAX), *id));
    owners.get(AGGREGATE_SHAPES - 1).copied()
}

/// Each vehicle a loaded save brings to `AGGREGATE_SHAPES`, after the entity whose colliders do.
pub(super) fn crossings(world: &mut World, order: &[Entity]) -> Vec<(Entity, Entity)> {
    let id = |e: Entity| world.get::<Networkable>(e).map(|n| n.id.0);
    let rank: HashMap<u64, usize> = order.iter().enumerate().filter_map(|(i, &e)| Some((id(e)?, i))).collect();
    let all: Vec<Entity> = vehicles(world).into_iter().map(|v| v.1).collect();
    all.into_iter().filter_map(|car| Some((order[*rank.get(&crossing(world, car, &rank)?)?], car))).collect()
}

/// Before a fixed step's scripts: vehicles gone since the last one free their ids, new ones take theirs, and those
/// grown past `AGGREGATE_SHAPES` take new ones. TODO(exact): kills and spawns interleave in vanilla's order.
pub fn sync(world: &mut World) {
    let now = vehicles(world);
    let Some(first) = world.get_non_send::<Scene>().map(|s| !s.wheel_ids.synced) else { return };
    let rank: HashMap<u64, usize> = if first {
        let order = crate::vehicle::attached_modules::load_order(world);
        order.into_iter().enumerate().filter_map(|(i, e)| Some((world.get::<Networkable>(e)?.id.0, i))).collect()
    } else {
        HashMap::new()
    };
    let at = |uid: u64| (rank.get(&uid).copied().unwrap_or(usize::MAX), uid);
    let mut crossed: Vec<_> = now
        .iter()
        .filter(|v| world.get_non_send::<Scene>().is_some_and(|s| s.wheel_ids.held.get(&v.1).is_none_or(|h| !h.aggregate)))
        .filter_map(|v| Some((at(crossing(world, v.1, &rank)?), v.1)))
        .collect();
    crossed.sort_unstable();
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    let ids = &mut s.wheel_ids;
    ids.synced = true;
    let alive: EntityHashSet = now.iter().map(|v| v.1).collect();
    for e in ids.holders() {
        if !alive.contains(&e) {
            ids.leave(e);
        }
    }
    let mut new: Vec<_> = now.into_iter().filter(|v| !ids.held.contains_key(&v.1)).collect();
    new.sort_by_key(|v| at(v.0));
    for (uid, e, rig) in new {
        ids.enter(e, uid, rig);
    }
    for (_, e) in crossed {
        ids.crossed(e);
    }
    if first {
        for e in ids.holders() {
            let h = &ids.held[&e];
            tracing::debug!(target: "physx_trace", "wheel ids {} {:?} {:?} {:?}", h.uid, h.root, h.children, h.joints);
        }
    }
}

/// After `e`'s VehicleFixedUpdate: whether its scripts left its wheels on.
pub fn after_update(world: &mut World, e: Entity) {
    if !world.get_non_send::<Scene>().is_some_and(|s| s.wheel_ids.holds(e)) {
        return;
    }
    let Some((kind, asleep)) = world.get::<Engine>(e).map(|en| (en.0.kind, en.0.horse.asleep)) else { return };
    let simulated = world.get_non_send::<Scene>().and_then(|s| s.cars.iter().find(|c| c.e == e)).map(|c| c.enabled.contains(&true));
    let on = match kind {
        Kind::Horse => !asleep,
        Kind::Heli => true,
        _ => simulated.unwrap_or_else(|| !super::wheel_stand_ins::parked(world, e)),
    };
    // TODO(exact): an unsimulated heli sleeps by PhysX's own rule; a crane 10 s after it settled on its suspension (`Rest` would be early)
    if on && simulated.is_none() && matches!(kind, Kind::Horse | Kind::Bike) {
        crate::entity::position_net::body_written(world, e);
    }
    if let Some(mut s) = world.get_non_send_mut::<Scene>() {
        s.wheel_ids.wheels(e, on);
    }
}
