//! `ServerProjectile` / `MortarServerProjectile` on a flying `TimedExplosive` (rockets,
//! cannonballs, mortar shells): `InitializeVelocity`, the spawn hit check, and one
//! `Time.fixedDeltaTime` step of `DoMovement` (the step clock and the body are `weapons::flight`'s).
//! Unity math on these paths is the bit-exact `math::unity`.

use bevy_ecs::prelude::*;
use rsf_physics::{Hit, Quat, Vec3 as PVec3, v3};

use super::data::ServerProjectileDef;
use super::flight::{Body, FIXED_DT, PROJECTILE_MASK, cast, hit_entity, set_pose};
use crate::entity::{Transform, network};
use crate::math::mathf;
use crate::math::unity::{self as u, transform};
use crate::physics::Physics;
use crate::probe::{self, Site, V};

/// `Physics.gravity`.
const GRAVITY: PVec3 = v3(0.0, -9.81, 0.0);

/// `transform.rotation = Quaternion.LookRotation(v.normalized)` as the Transform keeps it, and the
/// `transform.forward` it then has.
pub fn facing(v: PVec3) -> (Quat, PVec3) {
    let q = transform::store(u::look_rotation(u::normalized_v(v), PVec3::UP));
    (q, u::rotate(q, u::FORWARD))
}

/// port: ServerProjectile.InitializeVelocity — faces `v` (`AutomaticallyRotate`) and flies at it.
/// The caller inserts the returned body.
#[crate::probe::hit]
pub fn initialize_velocity(world: &mut World, e: Entity, v: PVec3) -> Body {
    let _probe = probe::call(world, "ServerProjectile.InitializeVelocity", |_| Site {
        ent: None,
        user: None,
        v: vec![("overrideVel", v.into())],
    });
    let body = Body::new(world, e, v);
    let stored = crate::entity::bounds::StoredRotation::new(facing(v).0);
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.rotation = stored.euler;
    }
    world.entity_mut(e).insert(stored);
    body
}

/// The tail of `BaseNetworkable.Spawn` for a flying explosive: `ServerInit` (its fuse),
/// `ServerInitPostNetworkGroupAssign` (the spawn hit check), then `SendNetworkUpdateImmediate`
/// unless that check blew it up. Returns whether it still exists.
pub fn spawn(world: &mut World, e: Entity) -> bool {
    if !init(world, e) {
        return false;
    }
    network::send_network_update_immediate(world, e);
    true
}

fn init(world: &mut World, e: Entity) -> bool {
    super::explosive::server_init(world, e);
    server_init_post_network_group_assign(world, e);
    world.get_entity(e).is_ok()
}

/// [`spawn`]'s `ServerInit` and spawn hit check for a `TimedExplosive` whose spawner left its type
/// state to `lifecycle::server_init` (console `entity.spawn`, `spawn::finish_entity`): a rocket
/// spawned at rest falls (`flight::Body::new`). A restored or already armed one is not this path's.
pub fn server_init_spawned(world: &mut World, e: Entity) {
    let armed = world.get::<super::explosive::Explosive>(e).is_some();
    if armed || world.get::<crate::entity::saved::Restored>(e).is_some() || super::explosive::fields(world, e).is_none() {
        return;
    }
    init(world, e);
}

/// port: ServerProjectile.ServerInitPostNetworkGroupAssign
#[crate::probe::hit]
fn server_init_post_network_group_assign(world: &mut World, e: Entity) {
    let Some(b) = world.get::<Body>(e).copied() else { return };
    if b.def.server_projectile.is_some_and(|sp| sp.run_spawn_hit_checks) {
        check_spawned_inside_collider(world, e, u::normalized_v(b.velocity));
    }
}

/// port: ServerProjectile.CheckSpawnedInsideCollider — touching anything where it spawned, the
/// first valid hit within 1 m behind it (against `direction`) is its impact.
#[crate::probe::hit]
fn check_spawned_inside_collider(world: &mut World, e: Entity, direction: PVec3) {
    let Some(b) = world.get::<Body>(e).copied() else { return };
    let sp = b.def.server_projectile.unwrap_or_default();
    let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    let _probe = probe::call(world, "ServerProjectile.CheckSpawnedInsideCollider", |w| Site {
        ent: None,
        user: None,
        v: vec![
            ("direction", direction.into()),
            ("this.baseEntity", V::ent(w, e)),
            ("this.transform.position", pos.into()),
        ],
    });
    let touching = world
        .resource::<Physics>()
        .game()
        .check_sphere(pos, mathf::max(sp.radius, 0.01), PROJECTILE_MASK);
    if !touching {
        return;
    }
    let back = PVec3::ZERO - direction;
    if let Some(h) = cast(world, e, pos, back, sp.radius, 1.0, PROJECTILE_MASK) {
        process_hit(world, e, b, pos, &h);
    }
}

/// port: MortarServerProjectile.StartLateralCurve — `false` (nothing set) unless `e` is a mortar
/// shell (`Mortar.Fire`'s `projectile is MortarServerProjectile`).
#[crate::probe::hit]
pub fn start_lateral_curve(world: &mut World, e: Entity, acceleration: PVec3, duration: f32) -> bool {
    let _probe = probe::call(world, "MortarServerProjectile.StartLateralCurve", |w| Site {
        ent: None,
        user: None,
        v: vec![
            ("acceleration", acceleration.into()),
            ("duration", duration.into()),
            ("this.baseEntity", V::ent(w, e)),
        ],
    });
    let Some(mut b) = world.get_mut::<Body>(e) else { return false };
    if !b.def.server_projectile.is_some_and(|sp| sp.mortar) {
        return false;
    }
    b.lateral = Some((acceleration, duration));
    true
}

/// port: ServerProjectile.GetVelocityStep — gravity
/// (`timeScale` 1), plus the lateral curve's acceleration while its time lasts.
/// port: MortarServerProjectile.GetVelocityStep
#[crate::probe::hit]
pub(super) fn velocity_step(world: &World, e: Entity, b: &mut Body, sp: &ServerProjectileDef) -> PVec3 {
    let gravity = GRAVITY * sp.gravity_modifier * FIXED_DT;
    if !sp.mortar {
        return gravity;
    }
    let probe = probe::call(world, "MortarServerProjectile.GetVelocityStep", |w| Site {
        ent: None,
        user: None,
        v: vec![("this.baseEntity", V::ent(w, e))],
    });
    let mut step = gravity;
    if let Some((a, left)) = b.lateral.filter(|&(_, left)| left > 0.0) {
        step = step + a * FIXED_DT;
        b.lateral = Some((a, left - FIXED_DT));
    }
    probe::ret(probe, step)
}

/// port: ServerProjectile.FixedUpdate — `DoMovement` each fixed step of a spawned server
/// projectile; the caller's step clock stops at `impacted` (`Body::moving`).
#[crate::probe::hit]
pub(super) fn fixed_update(world: &mut World, e: Entity, b: Body, sp: ServerProjectileDef, pos: PVec3) {
    match b.def.boomerang {
        Some(def) => super::boomerang_hit::do_movement(world, e, b, sp, def, pos),
        None => projectile_step(world, e, b, sp, pos),
    }
}

/// port: ServerProjectile.DoMovement (no swim, no AI filter): the velocity step,
/// the cast along the new velocity, the move along the old facing, then the new facing.
/// port: ServerProjectile.DoHitDetection
#[crate::probe::hit]
fn projectile_step(world: &mut World, e: Entity, mut b: Body, sp: ServerProjectileDef, pos: PVec3) {
    let probe = probe::call(world, "ServerProjectile.DoMovement", |w| Site {
        ent: None,
        user: None,
        v: vec![
            ("this.baseEntity", V::ent(w, e)),
            ("this.CurrentVelocity", b.velocity.into()),
            ("this.transform.position", pos.into()),
        ],
    });
    b.velocity = b.velocity + velocity_step(world, e, &mut b, &sp);
    let dist = u::magnitude(b.velocity) * FIXED_DT;
    let dir = u::normalized_v(b.velocity);
    if let Some(h) = cast(world, e, pos, dir, sp.radius, dist + sp.scan_range, PROJECTILE_MASK) {
        tracing::debug!(
            "projectile {pos:?} → hit owner {} (live {}) layer {:?} at {:?} ({:.2} m)",
            h.owner,
            hit_entity(world, &h).is_some(),
            h.layer,
            h.point,
            h.distance
        );
        process_hit(world, e, b, pos, &h);
        probe::ret(probe, false);
        return;
    }
    let at = pos + b.forward * dist;
    let mut stored = None;
    if !u::eq_v(b.velocity, PVec3::ZERO) {
        let (q, forward) = facing(b.velocity);
        b.forward = forward;
        stored = Some(crate::entity::bounds::StoredRotation::new(q));
    }
    world.entity_mut(e).insert(b);
    set_pose(world, e, at, stored.map(|s| s.euler.into()));
    if let Some(s) = stored {
        world.entity_mut(e).insert(s);
    }
    probe::ret(probe, true);
}

/// port: ServerProjectile.ProcessHit → TimedExplosive.ProjectileImpact: forward to 0.1 m short of
/// the hit, the hit normal, then its own `Explode`, then NpcNoiseManager.OnServerProjectileHit.
#[crate::probe::hit]
fn process_hit(world: &mut World, e: Entity, mut b: Body, pos: PVec3, h: &Hit) {
    let at = pos + b.forward * mathf::max(0.0, h.distance - 0.1);
    set_pose(world, e, at, None);
    b.stop();
    world.entity_mut(e).insert(b);
    if let Some(mut x) = world.get_mut::<super::explosive::Explosive>(e) {
        x.hit_normal = Some(h.normal);
    }
    let id = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0);
    super::explosive::explode_virtual(world, e);
    if let Some(id) = id {
        crate::animal::brain::noise::server_projectile_hit(world, id, at.into());
    }
}
