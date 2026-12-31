//! `VineMountable`'s swing between launch points: `Swing`, `ProcessMovement`, `OnArrived`, the vine a rider changes to.

use bevy_ecs::prelude::*;
use rsf_physics::library::PartShape;
use rsf_physics::{QueryFilter, Vec3, v3};

use super::trees::{self, FORWARD, find_vacant_arrival_point, get_point, look, point_ref, vines, vines_mut};
use super::{VineTimer, is_vine, level, place, position, rotation, start_replicating_pos, toward};
use crate::base::flags::{self, ON, RESERVED1, RESERVED2, RESERVED3};
use crate::deployable::ctx;
use crate::deployable::small::vine_port::{LaunchPoint, PointKey, get_swing_point_at_time_to};
use crate::determinism::start;
use crate::entity::{NetworkDirty, bounds, invoke::Invoke};
use crate::math::mathf::{clamp01, inverse_lerp_exact, move_towards, smooth_step};
use crate::math::unity::{add_v, angle_v, distance_v, euler, euler_angles, mul, normalized_v, rotate, scale_v, slerp, sub_v};

const DESCEND_MASK: i32 = 1_218_519_297;
const CONSTRUCTION: i32 = 2_097_152;

/// The fields `Swing` and `Descend` set up for `ProcessMovement`.
#[derive(Debug, Clone, Default)]
pub struct Run {
    pub(super) origin: Option<PointKey>,
    destination: Option<PointKey>,
    current_time: f32,
    pub(super) descending: bool,
    chain_target: Option<Entity>,
    last_valid: Vec3,
    /// `Time.time` at `lastValidLocationTime = 0`
    last_valid_at: f32,
}

fn run(world: &World, vine: Entity) -> Option<&Run> {
    vines(world).vines.get(&ctx::net_id(world, vine)).map(|v| &v.run)
}

fn run_mut(world: &mut World, vine: Entity) -> &mut Run {
    let id = ctx::net_id(world, vine);
    &mut vines_mut(world).vines.entry(id).or_default().run
}

fn point(world: &World, key: Option<PointKey>) -> Option<LaunchPoint> {
    get_point(world, point_ref(key?))
}

fn float(world: &World, vine: Entity, field: &str) -> f32 {
    let v = ctx::prefab(world, vine).and_then(|p| p.io.as_ref()?.get(field)?.as_f64());
    v.unwrap_or_default() as f32
}

/// port: VineMountable.GetTargetDestination — and `foundAngle`.
#[crate::probe::hit]
fn get_target_destination(world: &World, vine: Entity, from: Vec3, forward: Vec3) -> Option<(LaunchPoint, f32)> {
    let forward = v3(forward.x, 0.0, forward.z);
    let mut best: Option<(LaunchPoint, f32)> = None;
    for &d in &vines(world).vines.get(&ctx::net_id(world, vine))?.at.destinations {
        let Some(p) = get_point(world, d) else { continue };
        let n = toward(from, p.position);
        let angle = angle_v(forward, v3(n.x, 0.0, n.z));
        if best.as_ref().is_none_or(|b| angle < b.1) {
            best = Some((p, angle));
        }
    }
    best
}

/// port: VineMountable.Swing
#[crate::probe::hit]
pub(super) fn swing(world: &mut World, vine: Entity, player: Option<Entity>, mount: bool, to: Option<LaunchPoint>) {
    let forward = player.map_or(FORWARD, |p| crate::combat::player::body_forward(world, p));
    let from = position(world, player.unwrap_or(vine));
    let Some((origin, here)) = vines(world).vines.get(&ctx::net_id(world, vine)).map(|v| (v.at.origin, v.at.current_location)) else { return };
    let away = flags::has(world, vine, RESERVED1);
    let target = if away {
        get_point(world, origin)
    } else {
        to.or_else(|| get_target_destination(world, vine, from, forward).map(|t| t.0))
    };
    let Some(target) = target else {
        tracing::debug!(target: "rsf_server::validate", "VineMountable.Swing: no valid vine launch destination");
        return;
    };
    let at = position(world, vine);
    place(world, vine, at, look(toward(at, target.position)));
    let origin = get_point(world, here).map(|p| p.key);
    let r = run_mut(world, vine);
    r.origin = origin;
    r.destination = Some(target.key);
    if let Some(p) = player.filter(|_| mount) {
        super::mount_unchecked(world, p, vine);
    }
    let now = start::time(world);
    let r = run_mut(world, vine);
    r.last_valid = at;
    r.last_valid_at = now;
    r.current_time = 0.0;
    let id = ctx::net_id(world, vine);
    if let Some(v) = vines_mut(world).vines.get_mut(&id) {
        v.at.current_location = point_ref(target.key);
    }
    flags::set(world, vine, RESERVED1, !away);
    flags::set(world, vine, ON, true);
    flags::set(world, vine, RESERVED2, false);
    start_replicating_pos(world, vine);
}

/// `Descend`'s fields for `ProcessMovement`.
pub(super) fn begin_descend(world: &mut World, vine: Entity) {
    let origin = vines(world).vines.get(&ctx::net_id(world, vine)).and_then(|v| get_point(world, v.at.origin)).map(|p| p.key);
    let r = run_mut(world, vine);
    r.descending = true;
    r.origin = origin;
    r.current_time = 0.0;
}

/// port: VineMountable.ProcessMovement of a vine with an origin.
#[crate::probe::hit]
pub(super) fn process_movement(world: &mut World, vine: Entity) {
    let Some(r) = run(world, vine).cloned() else { return };
    let (origin, destination) = (point(world, r.origin), point(world, r.destination));
    let last = position(world, vine);
    let old = flags::get(world, vine);
    let dt = start::delta(world);
    flags::set(world, vine, RESERVED3, false);
    let current = move_towards(r.current_time, 1.0, float(world, vine, "moveSpeed") * dt);
    run_mut(world, vine).current_time = current;
    if let Some(origin) = origin.filter(|_| r.descending) {
        return descend_step(world, vine, &origin, old, dt);
    }
    let (Some(origin), Some(destination)) = (origin, destination) else {
        crate::vehicle::dismount::dismount_all_players(world, vine);
        let home = vines(world).vines.get(&ctx::net_id(world, vine)).and_then(|v| get_point(world, v.at.origin));
        if let Some(home) = home {
            on_arrived(world, vine, Some(&home));
        }
        return;
    };
    let now = start::time(world);
    if now - r.last_valid_at > 0.1 {
        let r = run_mut(world, vine);
        r.last_valid = last;
        r.last_valid_at = now;
    }
    let to = get_swing_point_at_time_to(&origin, smooth_step(0.0, 1.0, current), &destination);
    if blocked(world, vine, last, to) {
        let valid = run(world, vine).map_or(last, |r| r.last_valid);
        let valid = if distance_v(valid, origin.position) < 2.0 { origin.position } else { valid };
        run_mut(world, vine).last_valid = valid;
        let q = rotation(world, vine);
        place(world, vine, valid, q);
        return crate::vehicle::dismount::dismount_all_players(world, vine);
    }
    let q = turned(rotation(world, vine), last, to, dt, float(world, vine, "rotationSpeed"));
    place(world, vine, to, q);
    if current >= 1.0 {
        place(world, vine, get_swing_point_at_time_to(&origin, 1.0, &destination), q);
        on_arrived(world, vine, Some(&destination));
        finish(world, vine, old);
    }
}

/// The outer `FlagsUpdateScope`'s `Finished`, and the update when no flag changed.
fn finish(world: &mut World, vine: Entity, old: i32) {
    flags::set(world, vine, RESERVED3, true);
    if flags::get(world, vine) == old {
        world.entity_mut(vine).insert(NetworkDirty);
    }
}

fn descend_step(world: &mut World, vine: Entity, origin: &LaunchPoint, old: i32, dt: f32) {
    let at = position(world, vine);
    let ignore = Some(ctx::net_id(world, vine));
    let down = v3(-0.0, -1.0, -0.0);
    let hit = world.get_resource::<crate::physics::Physics>().and_then(|p| p.game().trace(at, down, 0.2, 50.0, DESCEND_MASK, ignore));
    let landed = hit.is_some_and(|h| h.distance < 1.5 && !crate::events::heli::targets::hit_entity(world, &h).is_some_and(|e| is_vine(world, e)));
    let q = rotation(world, vine);
    if !landed {
        let by = scale_v(scale_v(down, float(world, vine, "descendSpeed")), dt);
        return place(world, vine, add_v(at, rotate(q, by)), q);
    }
    if distance_v(at, origin.position) < 2.0 {
        place(world, vine, origin.position, q);
    }
    run_mut(world, vine).descending = false;
    flags::set(world, vine, RESERVED2, false);
    flags::set(world, vine, RESERVED1, false);
    on_arrived(world, vine, None);
    finish(world, vine, old);
    let q = rotation(world, vine);
    place(world, vine, origin.position, q);
}

/// `ProcessMovement`'s rotation: turned towards the way it moves, by `rotationSpeed`.
pub fn turned(q: rsf_physics::Quat, last: Vec3, to: Vec3, dt: f32, speed: f32) -> rsf_physics::Quat {
    let way = normalized_v(sub_v(to, last));
    let along = if way.x * way.x + way.y * way.y + way.z * way.z > f32::from_bits(1) { look(way) } else { q };
    let rise = ((f64::from(to.y) - f64::from(last.y)) / f64::from(dt)) as f32;
    let most = clamp01(inverse_lerp_exact(0.0, 6.0, rise.abs()));
    let e = euler_angles(q);
    let y = euler_angles(along).y.max(0.0 - most).min(most);
    slerp(q, mul(euler(v3(e.x, y, e.z)), along), dt * speed)
}

/// `GamePhysics.CapsuleSweep` of `ThisCollider` at the next point finds construction.
/// TODO(exact): rsf-physics has no capsule sweep: overlaps a radius apart along the way, which can miss a corner
fn blocked(world: &World, vine: Entity, at: Vec3, to: Vec3) -> bool {
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return false };
    let id = ctx::prefab(world, vine).map_or(0, |p| p.id);
    let capsule = phys.library.prefab(id).into_iter().flatten().find_map(|p| match p.shape {
        PartShape::Capsule { radius, height, .. } => Some((radius, height * 0.5)),
        _ => None,
    });
    let Some((radius, half)) = capsule else { return false };
    let (way, far) = (toward(at, to), distance_v(at, to) * 2.0);
    let filter = QueryFilter::mask(CONSTRUCTION).with_triggers();
    let mut gone = 0.0f32;
    loop {
        let c = add_v(to, scale_v(way, gone));
        if phys.world.check_capsule(v3(c.x, c.y - half, c.z), v3(c.x, c.y + half, c.z), radius, &filter) {
            return true;
        }
        if gone >= far {
            return false;
        }
        gone = (gone + radius.max(0.05)).min(far);
    }
}

/// port: VineMountable.OnArrived
/// TODO(exact): `OnPlayerDismounted`'s "vine_distance" stat and achievement
#[crate::probe::hit]
fn on_arrived(world: &mut World, vine: Entity, at: Option<&LaunchPoint>) {
    let f = rotate(rotation(world, vine), FORWARD);
    let here = position(world, vine);
    place(world, vine, here, level(v3(-f.x, -f.y, -f.z)));
    flags::set(world, vine, ON, false);
    if let Some(to) = at.and_then(|p| find_vacant_arrival_point(world, p, vine)) {
        let q = rotation(world, vine);
        place(world, vine, to, q);
    }
    let id = ctx::net_id(world, vine);
    if let Some(v) = vines_mut(world).vines.get_mut(&id) {
        v.wants_to_sync = false;
    }
    crate::entity::invoke_lockstep::invoke(world, vine, Invoke::Vine(VineTimer::StopReplicating), 0.5);
    let rider = crate::vehicle::mount::mounted_on(world, vine);
    crate::vehicle::dismount::dismount_all_players(world, vine);
    if let Some(next) = run(world, vine).and_then(|r| r.chain_target).filter(|&n| world.get_entity(n).is_ok()) {
        swing(world, next, rider, true, None);
    }
}

/// port: VineMountable.PlayerServerInput — a rider past halfway holding USE changes to a vine at the far end.
/// `VineMountable.allowChaining` is true (convars.json default).
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity, vine: Entity) {
    if !is_vine(world, vine) {
        return;
    }
    let held = world.get::<crate::entity::player::Player>(player).map_or(0, |p| p.buttons.0);
    run_mut(world, vine).chain_target = None;
    let Some(r) = run(world, vine).cloned() else { return };
    let Some(to) = point(world, r.destination).filter(|_| !r.descending && r.current_time > 0.5) else { return };
    if held & crate::entity::player::buttons::USE == 0 {
        return;
    }
    let mut near = Vec::new();
    vines(world).grids.mountables.query(to.position.x, to.position.z, 5.0, &mut near);
    let (at, forward) = (position(world, vine), rotate(rotation(world, vine), FORWARD));
    let next = near.into_iter().filter_map(|id| trees::entity(world, id)).find(|&e| {
        e != vine
            && bounds::distance(world, e, to.position) < 5.0
            && get_target_destination(world, e, at, forward).is_some_and(|(_, angle)| angle < 90.0)
    });
    run_mut(world, vine).chain_target = next;
}

/// port: VineMountable.AttackedByPlayer
#[crate::probe::hit]
pub(super) fn attacked_by_player(world: &mut World, vine: Entity, player: Entity) -> bool {
    let near = |world: &World, at: Vec3| bounds::distance(world, player, at) < 2.0;
    if near(world, position(world, vine)) {
        return false;
    }
    let Some(s) = vines(world).vines.get(&ctx::net_id(world, vine)).map(|v| v.at.clone()) else { return false };
    if flags::has(world, vine, RESERVED1) {
        if get_point(world, s.origin).is_some_and(|p| near(world, p.position)) {
            swing(world, vine, None, false, None);
            return true;
        }
        return false;
    }
    let to = s.destinations.iter().filter_map(|&d| get_point(world, d)).find(|p| near(world, p.position));
    if to.is_some() {
        swing(world, vine, None, false, to);
    }
    to.is_some()
}

/// port: VineMountable.AntiHackVelocity
#[crate::probe::hit]
pub fn antihack_velocity(world: &World, vine: Entity) -> f32 {
    let Some(r) = run(world, vine) else { return 1.0 };
    let (Some(a), Some(b)) = (point(world, r.origin), point(world, r.destination)) else { return 1.0 };
    let speed = float(world, vine, "moveSpeed");
    let time = if speed > 0.0 { 1.0 / speed } else { 1.0 };
    (distance_v(a.position, b.position) / time).clamp(1.0, 50.0)
}
