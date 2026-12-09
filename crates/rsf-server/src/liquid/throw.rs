//! `BaseLiquidVessel.ThrowContents` / `DoThrow`: a vessel's liquid thrown (or a lidless bucket's
//! spilt on a held change) as a `WaterBall`. The ball's flight is swept once at spawn (a point,
//! no drag) for its landing time, then flown along that sweep per fixed step (`fly`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::combat::player::body_forward;
use crate::entity::bounds::eyes_position;
use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke::{Invoke, schedule};
use crate::entity::network::send_network_update_immediate;
use crate::entity::player::Player;
use crate::entity::{Transform, spawn};
use super::splash::WaterLoad;
use crate::truth::Prefabs;
use crate::truth::weapon::VesselFields;

/// `DoThrow`'s `GamePhysics.Trace` mask.
const THROW_MASK: i32 = 1_084_293_377;
/// `WaterBall.ServerInit`'s `Invoke(Extinguish, 10f)`.
const EXTINGUISH_AFTER: f32 = 10.0;
const EXTINGUISH: &str = crate::entity::invoke_lockstep::kill::WATER_BALL;

pub(super) fn fields(world: &World, vessel: Entity) -> Option<VesselFields> {
    crate::deployable::ctx::prefab(world, vessel)?.fields.weapon.vessel.clone()
}

/// port: BaseLiquidVessel.ThrowContents (guard `FromOwner`) — thrown from the eyes with the
/// owner's estimated velocity plus `throwScale` forward; the 3P effect at the owner's feet.
#[crate::probe::hit]
pub fn throw_contents(world: &mut World, vessel: Entity) {
    let (Some(owner), Some(f)) = (owner_player(world, vessel), fields(world, vessel)) else {
        return;
    };
    let fwd = body_forward(world, owner);
    let velocity = crate::entity::estimated::get(world, owner).velocity + fwd * f.throw_scale;
    do_throw(world, vessel, velocity);
    if let Some(fx) = &f.throw_effect_3p {
        let at: PVec3 = world.get::<Transform>(owner).map_or(PVec3::ZERO, |t| t.position.into());
        let source = world.get::<Player>(owner).map_or(0, |p| p.userid);
        crate::combat::effects::run_at(world, fx, at, fwd, source);
    }
}

/// The vessel's item uid and its contents' slot 0 (uid, itemid, amount).
fn slot0(world: &World, owner: Entity, vessel: Entity) -> Option<(u64, (u64, i32, i32))> {
    let uid = world.get::<Held>(vessel)?.item_uid;
    let c = world.get::<PlayerInventory>(owner)?.containers.item(uid)?.contents.as_deref()?;
    let s = &c.items[c.slot(0)?];
    Some((uid, (s.uid, s.itemid, s.amount)))
}

/// port: BaseLiquidVessel.DoThrow — slot 0 of the vessel's contents, all of it, becomes a
/// `WaterBall` 1 m ahead of the eyes (short of what the ray hits). Its position argument is
/// unused in vanilla, so it is not taken here.
#[crate::probe::hit]
pub fn do_throw(world: &mut World, vessel: Entity, velocity: PVec3) {
    let Some(owner) = owner_player(world, vessel) else {
        return;
    };
    let Some((item, (uid, itemid, amount))) = slot0(world, owner, vessel).filter(|(_, s)| s.2 > 0) else {
        return;
    };
    let eyes = eyes_position(world, owner);
    let fwd = body_forward(world, owner);
    let game = world.resource::<crate::physics::Physics>().game();
    let dist = game
        .trace(eyes, fwd, 0.0, 1.0, THROW_MASK, None)
        .map_or(1.0, |h| (h.distance - 0.1).clamp(0.0, 1.0));
    let point = eyes + fwd * dist;
    if let Some(prefab) = fields(world, vessel)
        .and_then(|f| f.thrown_water_object)
        .and_then(|p| world.resource::<Prefabs>().id_of(&p))
    {
        spawn_water_ball(world, prefab, point, velocity, WaterLoad { itemid, amount });
    }
    crate::item_mod::use_content(world, owner, item, uid, amount);
    // Item.Remove queues the emptied stack: the heartbeat's DoRemoves dirties the container again.
    if let Some((c, _)) = world.get::<PlayerInventory>(owner).and_then(|i| i.containers.find(item)) {
        crate::item::removes::queue(world, owner, c);
    }
    send_network_update_immediate(world, vessel);
}

/// The ball's flight: its pose and velocity after the fixed steps flown, and its landing point,
/// if any. Every fixed step gravity acts twice: the rigidbody's own and `WaterBall.FixedUpdate`'s
/// `AddForce(gravity)`.
#[derive(Component, Debug, Clone, Copy)]
pub struct Landing {
    pub point: Option<PVec3>,
    at: PVec3,
    v: PVec3,
    flying: bool,
}

/// `CreateEntity` + `Spawn` (`syncPosition`: its position tick), `Invoke(Extinguish, 10)`; its
/// flight is swept ahead (`land_at`) and flown per fixed step (`fly`).
fn spawn_water_ball(world: &mut World, prefab: u32, at: PVec3, velocity: PVec3, load: WaterLoad) {
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let Some(e) = spawn::spawn_prefab(world, prefab, at.into(), crate::math::Vec3::ZERO, one) else {
        return;
    };
    crate::item_physics::net_position::start_synced(world, e);
    world.entity_mut(e).insert(load);
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::Kill(EXTINGUISH), EXTINGUISH_AFTER);
    let landing = land_at(world, at, velocity);
    world.entity_mut(e).insert(Landing { point: landing.map(|l| l.1), at, v: velocity, flying: true });
    if let Some((t, _)) = landing {
        schedule(world, e, Invoke::WaterBallLand, t);
    }
}

/// One fixed step from `at` with `v`: the hit (fraction of the step, point), else the new pose
/// and velocity.
fn step(game: &rsf_physics::game::GamePhysics<'_>, at: PVec3, mut v: PVec3) -> Result<(PVec3, PVec3), (f32, PVec3)> {
    use crate::item_physics::{FIXED_DT, MASK};
    v.y += 2.0 * crate::item_physics::integrate::GRAVITY * FIXED_DT;
    let step = v * FIXED_DT;
    let len = (step.x * step.x + step.y * step.y + step.z * step.z).sqrt();
    if len > 0.0
        && let Some(h) = game.trace(at, step * (1.0 / len), 0.0, len, MASK, None)
    {
        return Err((h.distance / len, h.point));
    }
    Ok((at + step, v))
}

/// When and where a ball from `at` with `velocity` first meets the world (`item_physics::MASK`,
/// fixed steps), within its 10 s.
fn land_at(world: &World, mut at: PVec3, mut v: PVec3) -> Option<(f32, PVec3)> {
    use crate::item_physics::FIXED_DT;
    let game = world.resource::<crate::physics::Physics>().game();
    let steps = (EXTINGUISH_AFTER / FIXED_DT) as u32; // as-ok: constants
    for n in 0..steps {
        match step(&game, at, v) {
            Ok(next) => (at, v) = next,
            Err((frac, p)) => return Some((n as f32 * FIXED_DT + FIXED_DT * frac, p)),
        }
    }
    None
}

/// One fixed step of every flying ball, in net id order: moved along its swept flight (its
/// position tick sends the moves), stopped where it lands (`OnCollisionEnter`'s `isKinematic`).
pub fn fly(world: &mut World) {
    let mut balls: Vec<(u64, Entity, Landing)> = world
        .query::<(Entity, &crate::entity::Networkable, &Landing)>()
        .iter(world)
        .filter(|(_, _, l)| l.flying)
        .map(|(e, n, l)| (n.id.0, e, *l))
        .collect();
    if balls.is_empty() {
        return;
    }
    balls.sort_unstable_by_key(|b| b.0);
    let physics = world.resource::<crate::physics::Physics>().clone();
    let game = physics.game();
    for (_, e, mut l) in balls {
        match step(&game, l.at, l.v) {
            Ok((at, v)) => (l.at, l.v) = (at, v),
            Err((_, p)) => (l.at, l.flying) = (p, false),
        }
        world.entity_mut(e).insert(l);
        if let Some(mut tf) = world.get_mut::<Transform>(e) {
            tf.position = l.at.into();
        }
        crate::item_physics::net_position::mark_changed(world, e);
    }
}

/// port: WaterBall.OnCollisionEnter — the splash (`splash::on_land`), the impact effect, then
/// `Invoke(Extinguish, 2f)`.
#[crate::probe::hit]
pub fn on_land(world: &mut World, e: Entity) {
    let Some(p) = world.get::<Landing>(e).and_then(|l| l.point) else {
        return;
    };
    super::splash::on_land(world, e, p);
    let fx = crate::deployable::ctx::prefab(world, e).and_then(|i| i.fields.weapon.water_explosion.clone());
    if let Some(fx) = fx {
        crate::combat::effects::run_at(world, &fx, p, rsf_physics::Vec3::UP, 0);
    }
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::Kill(EXTINGUISH), 2.0);
}

/// port: BaseLiquidVessel.OnHeldChanged's lidless half — the bucket spills, and its contents
/// lock while it is disabled (`ItemContainer.SetLocked`).
#[crate::probe::hit]
pub fn on_held_changed_lidless(world: &mut World, vessel: Entity, disabled: bool) {
    if fields(world, vessel).is_none_or(|f| f.has_lid) {
        return;
    }
    do_throw(world, vessel, PVec3::ZERO);
    let Some(owner) = owner_player(world, vessel) else {
        return;
    };
    let Some(uid) = world.get::<Held>(vessel).map(|h| h.item_uid) else {
        return;
    };
    let Some(mut inv) = world.get_mut::<PlayerInventory>(owner) else {
        return;
    };
    let Some((c, i)) = inv.containers.find(uid) else {
        return;
    };
    let top = &mut inv.containers.0[c];
    if let Some(contents) = top.items[i].contents.as_deref_mut() {
        let locked = crate::item::container_flags::IS_LOCKED;
        contents.flags = if disabled { contents.flags | locked } else { contents.flags & !locked };
        contents.dirty = true;
        top.dirty = true;
    }
    send_network_update_immediate(world, vessel);
}
