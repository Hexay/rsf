//! A thrown `TimedExplosive`'s or `DeployedRecorder`'s own Rigidbody as a PhysX body: launched with `DoThrowImpl`'s
//! velocity, gone at `SetMotionEnabled(false)` (stuck, or exploding on contact), back from rest at
//! `SetMotionEnabled(true)` (`UnStick`). Its touches call `TimedExplosive.OnCollision`; its pose
//! and velocities feed `weapons::flight`'s fixed-time position ticks and `Client_BodyVelocity`.
//! In a replay its recorded fall (`thrown_bodies` pins) is only a reference (`physx-rest`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_physx::reports::{Actor, Report};

use super::entity_actors::owner;
use super::{PhysxBody, Scene};
use crate::children::bone_id::HitCollider;
use crate::deployable::media::recorder::{self, is_recorder};
use crate::entity::Networkable;
use crate::weapons::data::RigidbodyDef;
use crate::weapons::explosive::Explosive;
use crate::weapons::flight::Body;
use crate::weapons::world_object::Parented;

/// `e`'s Rigidbody while it has one: a free (unparented) `TimedExplosive` moving under gravity
/// with an explosives.json Rigidbody, or a `DeployedRecorder`. `SetMotionEnabled(true)`'s new one keeps
/// mass, drags and collision mode only: no constraints.
fn eligible(world: &World, e: Entity, b: &Body) -> Option<RigidbodyDef> {
    if world.get::<Parented>(e).is_some() || !b.moving || !b.def.use_gravity || b.def.server_projectile.is_some() {
        return None;
    }
    if is_recorder(world, e) {
        let prefab = world.get::<Networkable>(e)?.prefab_id;
        return super::kinds::root_rigidbody(world.resource::<crate::truth::Prefabs>().get(prefab)?);
    }
    world.get::<Explosive>(e)?;
    let mut rb = b.def.rigidbody?;
    if b.had_rb {
        rb.constraints = 0;
    }
    Some(rb)
}

/// [`eligible`] for a body PhysX holds (`kinds::kind`).
pub(super) fn rigidbody(world: &World, e: Entity, b: &Body) -> Option<RigidbodyDef> {
    world.get::<PhysxBody>(e)?;
    eligible(world, e, b)
}

/// `DoThrowImpl`'s `SetVelocity`/`SetAngularVelocity` on a PhysX scene: the body joins at the
/// next step. Whether PhysX took it.
pub fn launch(world: &mut World, e: Entity, v: PVec3, w: PVec3) -> bool {
    let ok = (super::enabled(world) || super::thrown_only::on(world)) && world.get::<Body>(e).is_some_and(|b| eligible(world, e, b).is_some());
    if ok {
        world.entity_mut(e).insert(PhysxBody::Pending { v: [v.x, v.y, v.z], w: [w.x, w.y, w.z], asleep: false });
    }
    ok
}

/// port: TimedExplosive.SetMotionEnabled — off: the Rigidbody is destroyed (the body leaves the
/// scene at the next step, `bodies::remove_gone`); on: a fresh one at rest.
#[crate::probe::hit]
pub fn set_motion(world: &mut World, e: Entity, on: bool) {
    if !on {
        if world.get::<PhysxBody>(e).is_some() {
            world.entity_mut(e).remove::<PhysxBody>();
        }
        return;
    }
    if world.get::<PhysxBody>(e).is_none() {
        launch(world, e, PVec3::ZERO, PVec3::ZERO);
    }
}

/// port: BaseEntity.NetworkPositionTick — a PhysX body's fixed step in `flight::tick`: sent while
/// its transform changed, then six more. False when PhysX doesn't move `e`.
/// TODO(exact): two fixed steps in one frame send before both PhysX steps (vanilla interleaves them)
#[crate::probe::hit]
pub fn position_tick(world: &mut World, e: Entity) -> bool {
    if !matches!(world.get::<PhysxBody>(e), Some(PhysxBody::Pending { .. } | PhysxBody::Live { .. })) {
        return false;
    }
    let Some(mut b) = world.get_mut::<Body>(e) else { return false };
    if b.changed {
        b.stopped_ticks = 0;
    } else if b.stopped_ticks >= 6 {
        return true;
    } else {
        b.stopped_ticks += 1;
    }
    b.changed = false;
    crate::weapons::flight::moved(world, e);
    true
}

/// After a step (`bodies::write_back`): a thrown body's velocities and `transform.hasChanged`; a
/// fresh sleep is reported against its recorded fall. False for any other body.
/// TODO(exact): sends the step pose; Unity interpolates these bodies (`m_Interpolate` 1)
pub(super) fn after_step(world: &mut World, e: Entity, st: &rsf_physx::State, changed: bool, fell_asleep: bool) -> bool {
    let Some(mut b) = world.get_mut::<Body>(e) else { return false };
    b.velocity = rsf_physics::v3(st.v[0], st.v[1], st.v[2]);
    b.angular = rsf_physics::v3(st.w[0], st.w[1], st.w[2]);
    b.changed |= changed;
    if fell_asleep {
        report_rest(world, e, st.p);
    }
    true
}

/// One `physx-rest` line: the rest against the recorded thrown fall of this prefab ending nearest.
fn report_rest(world: &World, e: Entity, p: [f32; 3]) {
    let (uid, prefab) = world.get::<Networkable>(e).map_or((0, 0), |n| (n.id.0, n.prefab_id));
    let d = |q: [f32; 3]| (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f32>().sqrt();
    let last = world.get_resource::<crate::gather::pins::SpawnPins>().and_then(|pins| {
        pins.thrown_bodies.iter().filter(|b| b.prefab == prefab).filter_map(|b| b.track.last().map(|s| s.pos)).min_by(|a, b| d(*a).total_cmp(&d(*b)))
    });
    match last {
        Some(v) => tracing::info!("physx-rest uid {uid} prefab {prefab} vanilla thrown exact {} dpos {:.3e} pos {p:?} vanilla {v:?}", p.map(f32::to_bits) == v.map(f32::to_bits), d(v)),
        None => tracing::info!("physx-rest uid {uid} prefab {prefab} thrown pos {p:?} no reference"),
    }
}

/// The entity on the other side of a report, and its collider as `DoStick` gets it.
fn other(world: &World, s: &Scene, live: &HashMap<u32, Entity>, (a, shape): (Actor, u32)) -> Option<(Entity, Option<HitCollider>)> {
    if let Actor::Dynamic(id) = a
        && let Some(&e) = live.get(&id)
    {
        // TODO(exact): a body's hit collider (bone lookup falls back to `closest`)
        return Some((e, None));
    }
    // TODO(exact): a simulated car's actor (`cars`) maps to no entity here
    let (e, owned) = owner(&s.cells, a, shape)?;
    let n = world.get::<Networkable>(e)?;
    let (pos, q) = crate::entity::child_colliders::pose(world, e);
    let bounds = s.cells.part_bounds(&super::cells::Parts::of(world, e, n.prefab_id), (pos, q, crate::entity::bounds::scale_of(world, e)), owned);
    Some((e, bounds.map(|bounds| HitCollider { owner: n.id.0, bounds })))
}

/// port: EntityCollisionMessage.OnCollisionEnter — each report naming a thrown body (actor 0's
/// side first) calls its `OnCollision` with the other side's entity, unless either is gone or the
/// same entity; the normal points out of the other shape. A body stuck by an earlier report of
/// the same batch still hears, with its velocity before the batch (see `stick::on_contact`).
/// TODO(exact): `IgnoreCollision` for a refused stick is not applied; two shapes of one actor
/// (r30's C4 in a Bradley) report in the reverse of vanilla's stick order
#[crate::probe::hit]
pub(super) fn on_reports(world: &mut World, reports: &[Report]) {
    if reports.is_empty() {
        return;
    }
    let live: HashMap<u32, Entity> = world
        .query::<(Entity, &PhysxBody)>()
        .iter(world)
        .filter_map(|(e, b)| match *b {
            PhysxBody::Live { id, .. } => Some((id, e)),
            _ => None,
        })
        .collect();
    let before: HashMap<Entity, (bool, PVec3)> = live
        .values()
        .filter_map(|&e| Some((e, (world.get::<Parented>(e).is_some(), world.get::<Body>(e)?.velocity))))
        .collect();
    for r in reports {
        for (me, them, sign) in [(r.a, r.b, 1.0f32), (r.b, r.a, -1.0)] {
            hear(world, &live, &before, r, me, them, sign);
        }
    }
}

fn hear(world: &mut World, live: &HashMap<u32, Entity>, before: &HashMap<Entity, (bool, PVec3)>, r: &Report, me: (Actor, u32), them: (Actor, u32), sign: f32) {
    let Actor::Dynamic(id) = me.0 else { return };
    let Some(&e) = live.get(&id) else { return };
    let Some(&(stuck, velocity)) = before.get(&e) else { return };
    if stuck || world.get_entity(e).is_err() || (world.get::<Explosive>(e).is_none() && !is_recorder(world, e)) {
        return;
    }
    let Some(b) = world.get::<Body>(e).copied() else { return };
    let hit = world.get_non_send::<Scene>().and_then(|s| other(world, s, live, them));
    let (target, collider) = hit.map_or((None, None), |(t, c)| (Some(t), c));
    if target == Some(e) || target.is_some_and(|t| world.get_entity(t).is_err()) {
        return;
    }
    let point = rsf_physics::v3(r.point[0], r.point[1], r.point[2]);
    let normal = rsf_physics::v3(r.normal[0] * sign, r.normal[1] * sign, r.normal[2] * sign);
    if is_recorder(world, e) {
        recorder::on_collision(world, e, (point, normal, collider), target);
        crate::weapons::flight::moved(world, e);
        return;
    }
    let speed = crate::entity::tick_history::magnitude(velocity);
    crate::weapons::explosive::stick::on_contact(world, e, (point, normal, collider), target, speed, b.last_bounce);
}
