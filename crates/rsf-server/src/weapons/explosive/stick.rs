//! `TimedExplosive.DoStick` / `UnStick` / `CanStickTo`: a satchel, C4 or stuck beancan parented
//! to the entity it hit, at the contact point facing out of the surface.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::children::bone_id::HitCollider;

use super::{Explosive, fields};
use crate::building::geom::{inverse, look_rotation, mul, rot};
use crate::entity::bounds::rotation_of;
use crate::entity::{NetworkDirty, Transform};
use crate::truth::{Prefabs, StringPool};
use crate::weapons::flight::Body;
use crate::weapons::world_object::{Parented, euler_of};

fn is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

/// port: TimedExplosive.CanStickTo — not decor deployables,
/// drones or the travelling vendor; a dud only while its wick burns.
/// port: DudTimedExplosive.CanStickTo
#[crate::probe::hit]
pub fn can_stick_to(world: &World, e: Entity, target: Entity) -> bool {
    if is(world, target, "Drone") || is(world, target, "TravellingVendor") {
        return false;
    }
    // TODO DecorDeployable: a component the truth dump does not list per prefab.
    let dud = fields(world, e).is_some_and(|f| f.dud.is_some());
    !dud || super::has_flag(world, e, crate::weapons::world_object::flags::ON)
}

/// port: TimedExplosive.DoStick — onto another explosive's parent (if it has one), motion off,
/// at `position` facing `normal` (`LookRotation(normal, up)`), parented on `collider`'s bone
/// (`FindBoneID`; a MotorRowboat's `closest` parents to its root), `SetJustAttacked` on a combat
/// parent, the stick effect.
#[crate::probe::hit]
pub fn do_stick(world: &mut World, e: Entity, position: PVec3, normal: PVec3, ent: Entity, collider: Option<HitCollider>) {
    let Some((target, position)) = through_explosive(world, ent, position) else {
        return;
    };
    if let Some(mut b) = world.get_mut::<Body>(e) {
        b.stop();
    }
    #[cfg(feature = "physx")]
    crate::item_physics::physx::thrown::set_motion(world, e, false);
    if is_own_child(world, e, target) {
        return;
    }
    place_on(world, e, position, normal, target, collider);
    if world.get::<crate::combat::hurt::Combat>(target).is_some() {
        crate::combat::hurt::set_just_attacked(world, target);
    }
    if let Some(fx) = fields(world, e).and_then(|f| f.stick_effect) {
        let at = position;
        super::super::effects::run_broadcast(world, &fx, at, PVec3::UP);
    }
}

/// `DoStick`'s hop: hitting an explosive sticks onto its parent at its position; an unparented
/// one takes nothing (`None`).
pub(crate) fn through_explosive(world: &World, ent: Entity, position: PVec3) -> Option<(Entity, PVec3)> {
    if world.get::<Explosive>(ent).is_none() {
        return Some((ent, position));
    }
    let p = world.get::<Parented>(ent).copied()?;
    Some((p.parent, world.get::<Transform>(ent).map_or(position, |t| t.position.into())))
}

/// `HasChild(ent)` (or itself).
pub(crate) fn is_own_child(world: &World, e: Entity, target: Entity) -> bool {
    target == e || world.get::<Parented>(target).is_some_and(|p| p.parent == e)
}

/// `DoStick`'s placement: at `position` facing `normal` (`LookRotation(normal, transform.up)`),
/// `SetParent(target, FindBoneID(collider), worldPositionStays)` (no collider: `closest`; a
/// MotorRowboat's `closest`: its root).
pub(crate) fn place_on(world: &mut World, e: Entity, position: PVec3, normal: PVec3, target: Entity, collider: Option<HitCollider>) {
    let up = rotation_of(world, e).rotate(PVec3::UP);
    let world_rot = look_rotation(normal, up);
    let parent_rot = rotation_of(world, target);
    let parent_pos: PVec3 = world
        .get::<Transform>(target)
        .map_or(PVec3::ZERO, |t| t.position.into());
    let closest = world.resource::<StringPool>().get("closest");
    // on another explosive's parent the collider is that explosive's: its owner never matches
    let bone = crate::children::bone_id::find_bone_id(world, target, collider);
    let rotation = euler_of(world_rot);
    if bone != closest {
        // the stored quaternion, not its Euler round trip, is what SetParent makes local
        let stored = crate::entity::bounds::StoredRotation::new(world_rot);
        world.entity_mut(e).insert((Transform { position: position.into(), rotation: stored.euler }, stored));
        crate::children::parenting::set_parent(world, e, Some(target), bone, true, false);
    } else {
        let bone = if collider.is_some() && is(world, target, "MotorRowboat") { 0 } else { closest };
        let p = Parented {
            parent: target,
            bone,
            local_pos: rot(inverse(parent_rot), position - parent_pos),
            local_rot: mul(inverse(parent_rot), world_rot),
        };
        world.entity_mut(e).insert((p, Transform { position: position.into(), rotation: rotation.into() }, NetworkDirty));
    }
    crate::entity::colliders::move_colliders(world, e);
}

/// `TimedExplosive.DoBounceEffect`'s spacing.
const BOUNCE_SPACING: f32 = 0.2;

/// port: TimedExplosive.OnCollision — stick (`CanStickTo`; terrain and world meshes have no
/// entity: no stick), a contact explosion 15 ms later, else the bounce effect.
#[crate::probe::hit]
pub fn on_collision(world: &mut World, e: Entity, h: &rsf_physics::Hit, target: Option<Entity>, speed: f32, last_bounce: f32) {
    let c = HitCollider::of(world, h.collider);
    on_contact(world, e, (h.point, h.normal, c), target, speed, last_bounce);
}

/// [`on_collision`] at a contact (point, normal out of the surface hit, its collider); `speed`:
/// the body's speed for the bounce effect. Motion off for a contact explosion
/// (`SetMotionEnabled(false)`; a stick's is `do_stick`'s). No `IsStuck()` test: it is false
/// while the Rigidbody exists, and `DoStick` destroys it (and the collision message component)
/// with `Object.Destroy`, which waits for the frame's end. So every contact of the step that
/// stuck it still calls `OnCollision` and sticks again (r30: two `c4_stick`), and a body stuck
/// in an earlier step gets no contacts.
pub fn on_contact(world: &mut World, e: Entity, (point, normal, collider): (PVec3, PVec3, Option<HitCollider>), target: Option<Entity>, speed: f32, last_bounce: f32) {
    let Some(f) = fields(world, e) else {
        return;
    };
    if f.can_stick
        && let Some(t) = target.filter(|&t| can_stick_to(world, e, t))
    {
        do_stick(world, e, point, normal, t, collider);
    }
    if f.explode_on_contact {
        let fuse_now = crate::determinism::start::time(world);
        if let Some(mut x) = world.get_mut::<Explosive>(e) {
            x.hit_normal = Some(normal);
            x.explode_at = Some(fuse_now + 0.015);
        }
        #[cfg(feature = "physx")]
        crate::item_physics::physx::thrown::set_motion(world, e, false);
        return;
    }
    bounce(world, e, f, point, speed, last_bounce);
}

/// port: TimedExplosive.OnCollision — its bounce effect alone: a recorded fall's first contact
/// (`body_pins`), where vanilla neither stuck nor exploded.
#[crate::probe::hit]
pub fn on_pinned_contact(world: &mut World, e: Entity, speed: f32, last_bounce: f32) {
    let (Some(f), Some(at)) = (fields(world, e), world.get::<Transform>(e).map(|t| PVec3::from(t.position))) else {
        return;
    };
    bounce(world, e, f, at, speed, last_bounce);
}

fn bounce(world: &mut World, e: Entity, f: crate::truth::weapon::ExplosiveFields, fallback: PVec3, speed: f32, last_bounce: f32) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    if let Some(fx) = f.bounce_effect.filter(|_| now - last_bounce >= BOUNCE_SPACING && speed >= 1.0) {
        let at: PVec3 = world.get::<Transform>(e).map_or(fallback, |t| t.position.into());
        super::super::effects::run_broadcast(world, &fx, at, PVec3::UP);
        if let Some(mut b) = world.get_mut::<Body>(e) {
            b.last_bounce = now;
        }
    }
}

/// A restored explosive (`SaveRestore.Load`, then `ServerInit`): its fuse, and a stuck one back on
/// its saved `parentEntity`/`parentBone` at its parent-local pose (`BaseEntity.Load`), motion off.
/// [`post_server_load`] sticks it again.
pub fn server_init_loaded(world: &mut World, e: Entity) {
    let Some(r) = world.get::<crate::entity::saved::Restored>(e) else { return };
    if world.get::<Explosive>(e).is_some() || fields(world, e).is_none() {
        return;
    }
    let parent = r.0.parent.as_deref().filter(|p| p.uid.0 != 0).map(|p| (p.uid.0, p.bone));
    super::server_init(world, e);
    let Some((uid, bone)) = parent else { return };
    let Some(&p) = world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(uid)) else { return };
    let (bone, at) = crate::children::parenting::bone_pose(world, p, bone);
    crate::children::parenting::attach_restored(world, e, p, bone, at);
    if let Some(mut b) = world.get_mut::<Body>(e) {
        b.stop();
    }
}

/// Every loaded stuck explosive's [`restick`], in net id order. Not in a replayed window (a live
/// snapshot: vanilla never ran PostServerLoad there).
pub fn post_server_load(world: &mut World) {
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        return;
    }
    let mut es: Vec<(u64, Entity)> = world
        .query_filtered::<(Entity, &crate::entity::Networkable), (With<Explosive>, With<Parented>, With<crate::entity::saved::Restored>)>()
        .iter(world)
        .map(|(e, n)| (n.id.0, e))
        .collect();
    es.sort_unstable();
    for (_, e) in es {
        restick(world, e);
    }
}

/// port: TimedExplosive.PostServerLoad — on a valid parent, `DoStick(transform.position,
/// transform.forward, parent, null)`: no collider, so the bone becomes `closest`.
#[crate::probe::hit]
pub fn restick(world: &mut World, e: Entity) {
    let Some(p) = world.get::<Parented>(e).map(|p| p.parent).filter(|&p| world.get_entity(p).is_ok()) else {
        return;
    };
    let Some((at, q)) = crate::children::parenting::world_pose(world, e) else { return };
    do_stick(world, e, at, q.rotate(rsf_physics::v3(0.0, 0.0, 1.0)), p, None);
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "hadRB",
        read: |w, e| w.get::<Explosive>(e).and(w.get::<Body>(e)).map(|b| crate::probe::V::from(b.had_rb)),
        set: Some(|w, e, v| {
            let had = v.as_bool().ok_or_else(|| format!("not a bool: {v}"))?;
            w.get_mut::<Body>(e).ok_or("no Body")?.had_rb = had;
            Ok(())
        }),
    }
}

/// Whether `e` is of a class with `DoStick` / `UnStick`.
pub fn sticks(world: &World, e: Entity) -> bool {
    world.get::<Explosive>(e).is_some() || crate::deployable::media::recorder::is_recorder(world, e)
}

/// What is stuck to `parent` (any order); on its `closest` bone it carries no `SpawnedBy` (`place_on`).
pub fn stuck_on(world: &mut World, parent: Entity) -> Vec<Entity> {
    let mut v = crate::entity::net_cached::with_query::<(Entity, &Parented), (), _>(world, |q, w| {
        q.iter(w).filter(|(_, p)| p.parent == parent).map(|(e, _)| e).collect::<Vec<_>>()
    });
    v.retain(|&e| sticks(world, e));
    v
}

/// port: TimedExplosive.UnStick — unparented where it is, motion back on.
/// port: DeployedRecorder.UnStick
#[crate::probe::hit]
pub fn unstick(world: &mut World, e: Entity) {
    use crate::children::parenting;
    if crate::children::parent_of(world, e).is_none() {
        return;
    }
    if let Some((pos, rot)) = parenting::world_pose(world, e) {
        parenting::set_pose(world, e, pos, rot);
    }
    parenting::set_parent(world, e, None, 0, true, true);
    let next = crate::weapons::body_pins::next_fixed_step(world);
    if let Some(mut b) = world.get_mut::<Body>(e) {
        b.resume();
        b.next_step = next;
    }
    #[cfg(feature = "physx")]
    crate::item_physics::physx::thrown::set_motion(world, e, true);
}
