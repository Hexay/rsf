//! `SwimmingNPC.swimQueue` (ServerMgr.Update's `SwimmingNPC.BudgetedSwim`): each live swimmer's
//! `ServerSwim` — obstacle avoidance, turn toward `destination`, speed, then the forward step.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::swimming::{Swim, water_clamp, water_depth};
use crate::base::flags::{self, RESERVED8, RESERVED12};
use crate::entity::bounds::{StoredRotation, transform_rotation};
use crate::entity::{Networkable, Transform, colliders};
use crate::item_physics::net_position::PositionTick;
use crate::math::{mathf, rot, unity};
use crate::truth::Prefabs;
use crate::truth::npc_fields::SwimFields;

const MAX_SWIM_DELTA: f32 = 0.25;
const OBSTACLE_DETECTION_RANGE: f32 = 5.0;
const OBSTACLE_MASK: i32 = 1_503_764_737;
const FORWARD: PVec3 = v3(0.0, 0.0, 1.0);
const RIGHT: PVec3 = v3(1.0, 0.0, 0.0);
const UP: PVec3 = v3(0.0, 1.0, 0.0);

/// The vanilla instant [`frame`] last ran at.
#[derive(Resource)]
struct Pass(f64);

/// port: PersistentObjectWorkQueue.RunList for `swimQueue` — every swimmer with a live brain; the
/// `ocean_critters_movement_frametime` budget is taken as never hit. A brainless swimmer is a
/// replay puppet or one whose FSM ours doesn't run, so nothing would set its `destination` or
/// deactivate it (vanilla's unwatched ones sit deactivated): it stays put.
// ServerSwim reads only the static world (its casts' mask has no AI layer), so swimmer order can't matter
#[crate::probe::hit]
pub fn frame(world: &mut World) {
    let now = crate::clocks::vanilla::time(world);
    // one pass per vanilla instant, as `animal::brain::frame`: a repeat would re-store the rotation
    if world.get_resource::<Pass>().is_some_and(|p| p.0 >= now) {
        return;
    }
    world.insert_resource(Pass(now));
    let swimmers: Vec<Entity> =
        crate::entity::net_cached::with_query::<Entity, (With<Swim>, With<super::brain::Brain>), _>(world, |q, w| q.iter(w).collect());
    for e in swimmers {
        run_job(world, e);
    }
}

/// port: SwimmingNPC.SwimWorkQueue.RunJob
#[crate::probe::hit]
pub fn run_job(world: &mut World, e: Entity) {
    if should_add(world, e) {
        server_swim(world, e);
    }
}

/// port: SwimmingNPC.SwimWorkQueue.ShouldAdd
#[crate::probe::hit]
pub fn should_add(world: &World, e: Entity) -> bool {
    world.get_entity(e).is_ok() && !crate::combat::state::is_dead(world, e)
}

/// port: SwimmingNPC.IsDeactivated
#[crate::probe::hit]
pub fn is_deactivated(world: &World, e: Entity) -> bool {
    flags::has(world, e, RESERVED12)
}

/// The swimmer's state for one `ServerSwim`: its fields, `Swim`, and its pose.
struct Swimmer {
    f: SwimFields,
    s: Swim,
    pos: PVec3,
    rot: Quat,
    /// `SeaTurtle.IsFleeing()`; None: not a SeaTurtle.
    fleeing: Option<bool>,
}

/// port: SwimmingNPC.ServerSwim
#[crate::probe::hit]
pub fn server_swim(world: &mut World, e: Entity) {
    if is_deactivated(world, e) {
        return;
    }
    let Some(mut m) = swimmer(world, e) else { return };
    let now = crate::clocks::vanilla::time(world) as f32;
    let delta = mathf::min(now - m.s.last_swim_tick, MAX_SWIM_DELTA);
    m.s.last_swim_tick = now;
    update_obstacle_avoidance(world, &mut m, delta);
    let turned = update_direction(world, e, &mut m, delta);
    update_speed(&mut m, delta);
    let moved = update_position(world, e, &mut m, delta);
    write_pose(world, e, &m, turned, moved);
}

fn swimmer(world: &World, e: Entity) -> Option<Swimmer> {
    let info = world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)?;
    let f = info.fields.npc.swim?;
    let fleeing = info.is("SeaTurtle").then(|| flags::has(world, e, RESERVED8));
    let pos = world.get::<Transform>(e)?.position.into();
    Some(Swimmer { f, s: *world.get::<Swim>(e)?, pos, rot: transform_rotation(world, e), fleeing })
}

/// port: SwimmingNPC.UpdateObstacleAvoidance
#[crate::probe::hit]
fn update_obstacle_avoidance(world: &World, m: &mut Swimmer, delta: f32) {
    m.s.time_since_last_obstacle_check += delta;
    if m.s.time_since_last_obstacle_check < 0.5 {
        return;
    }
    let forward = unity::rotate(m.rot, FORWARD);
    let right = unity::rotate(m.rot, RIGHT);
    let radius = m.f.obstacle_detection_radius;
    let cast = |o: PVec3| crate::events::heli::flight::sphere_cast(world, o, forward, radius, OBSTACLE_DETECTION_RANGE, OBSTACLE_MASK);
    if let Some(hit) = cast(m.pos) {
        let below = unity::add_v(m.pos, unity::scale_v(v3(0.0, -1.0, 0.0), 0.25));
        let side = unity::scale_v(right, 0.25);
        let a = cast(unity::add_v(below, side)).map_or(PVec3::ZERO, |h| h.point);
        let b = cast(unity::sub_v(below, side)).map_or(PVec3::ZERO, |h| h.point);
        let mut normal = hit.normal;
        if !unity::eq_v(a, PVec3::ZERO) && !unity::eq_v(b, PVec3::ZERO) {
            let (n, _) = unity::plane3(hit.point, a, b);
            if !unity::eq_v(n, PVec3::ZERO) {
                normal = n;
            }
        }
        m.s.cached_obstacle_normal = normal.into();
        m.s.obstacle_avoidance_scale = 1.0 - mathf::inverse_lerp_exact(2.0, OBSTACLE_DETECTION_RANGE * 0.75, hit.distance);
    } else {
        m.s.obstacle_avoidance_scale = mathf::move_towards(m.s.obstacle_avoidance_scale, 0.0, m.s.time_since_last_obstacle_check * 2.0);
    }
    m.s.time_since_last_obstacle_check = 0.0;
}

/// port: SwimmingNPC.GetTurnSpeed
/// port: SeaTurtle.GetTurnSpeed
#[crate::probe::hit]
fn turn_speed(m: &Swimmer) -> f32 {
    if m.fleeing == Some(true) {
        return m.f.max_turn_speed;
    }
    if m.s.obstacle_avoidance_scale != 0.0 {
        return mathf::lerp_exact(m.f.min_turn_speed, m.f.max_turn_speed, m.s.obstacle_avoidance_scale);
    }
    m.f.min_turn_speed
}

/// port: SwimmingNPC.UpdateDirection — true when it set `transform.rotation`.
#[crate::probe::hit]
fn update_direction(world: &World, e: Entity, m: &mut Swimmer, delta: f32) -> bool {
    let right = unity::rotate(m.rot, RIGHT);
    let dest = water_clamp(world, e, m.s.destination).into();
    let mut vector = unity::normalized_v(unity::sub_v(dest, m.pos));
    if m.s.obstacle_avoidance_scale != 0.0 {
        let normal: PVec3 = m.s.cached_obstacle_normal.into();
        let away = if unity::eq_v(normal, PVec3::ZERO) {
            right
        } else {
            let lhs = unity::rotate(rot::look_rotation_forced_up(normal, UP), FORWARD);
            let left = unity::scale_v(right, -1.0);
            if unity::dot_v(lhs, right) > unity::dot_v(lhs, left) { right } else { left }
        };
        vector = unity::normalized_v(unity::scale_v(away, m.s.obstacle_avoidance_scale));
    }
    if unity::eq_v(vector, PVec3::ZERO) {
        return false;
    }
    let b = unity::look_rotation(vector, UP);
    m.rot = crate::math::unity::transform::store(unity::lerp(m.rot, b, delta * turn_speed(m)));
    true
}

/// port: SwimmingNPC.UpdateSpeed
/// port: SwimmingNPC.GetDesiredSpeed
/// port: SeaTurtle.GetDesiredSpeed
#[crate::probe::hit]
fn update_speed(m: &mut Swimmer, delta: f32) {
    let desired = if m.fleeing == Some(true) { m.f.max_speed } else { m.f.min_speed };
    m.s.current_speed = mathf::lerp_exact(m.s.current_speed, desired, delta * 4.0);
}

/// port: SwimmingNPC.UpdatePosition — true when it set `transform.position`.
#[crate::probe::hit]
fn update_position(world: &World, e: Entity, m: &mut Swimmer, delta: f32) -> bool {
    let forward = unity::rotate(m.rot, FORWARD);
    let point = unity::add_v(m.pos, unity::scale_v(unity::scale_v(forward, m.s.current_speed), delta));
    if water_depth(world, point.into()) < 0.2 {
        return false;
    }
    m.pos = water_clamp(world, e, point.into()).into();
    true
}

fn write_pose(world: &mut World, e: Entity, m: &Swimmer, turned: bool, moved: bool) {
    world.entity_mut(e).insert(m.s);
    if !turned && !moved {
        return;
    }
    let stored = turned.then(|| StoredRotation { q: m.rot, euler: unity::euler_angles(m.rot).into() });
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = m.pos.into();
        if let Some(s) = &stored {
            tf.rotation = s.euler;
        }
    }
    if let Some(s) = stored {
        world.entity_mut(e).insert(s);
    }
    if let Some(mut t) = world.get_mut::<PositionTick>(e) {
        t.changed = true;
    }
    colliders::move_colliders(world, e);
}
