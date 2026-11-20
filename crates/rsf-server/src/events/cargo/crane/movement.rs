//! The crane's per-frame invokes: `CountdownDelay` and `ProcessCraneMovement` (rotate to the
//! container, lift, carry, drop and parent it onto the ship, rotate back), all at
//! `Time.deltaTime` rates; a ship that left takes the queue down with it.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, quat, v3};

use super::tower::{self, tower_position};
use super::{Crane, State, cancel_process, check_move_queue, container, container_entity};
use crate::base::flags::{BUSY, RESERVED1};
use crate::deployable::ctx;
use crate::math::mathf;
use crate::math::unity::{self, angle_v, normalized_v, transform::inverse_transform_point, transform::local, transform::store};
use crate::stability::socket::distance;

const UP: PVec3 = v3(0.0, 1.0, 0.0);
/// `Mathf.Max(15.585f, …)`: the carry height floor.
const MIN_HEIGHT: f32 = 15.585;

fn dt(world: &World) -> f32 {
    world.resource::<crate::sim::SimTime>().delta
}

fn with_y(v: PVec3, y: f32) -> PVec3 {
    v3(v.x, y, v.z)
}

fn rotate_towards(from: Quat, to: Quat, deg: f32) -> Quat {
    let a = |q: Quat| [q.x, q.y, q.z, q.w];
    let r = rsf_ai::agent::rotation::rotate_towards_mono(a(from), a(to), deg);
    quat(r[0], r[1], r[2], r[3])
}

/// port: Vector3.MoveTowards (managed): a step of `max` along the delta, or the target.
#[crate::probe::hit]
fn move_towards(current: PVec3, target: PVec3, max: f32) -> PVec3 {
    let w = f64::from;
    let (x, y, z) = (target.x - current.x, target.y - current.y, target.z - current.z);
    let sq = (w(x) * w(x) + w(y) * w(y) + w(z) * w(z)) as f32;
    if sq == 0.0 || (max >= 0.0 && w(sq) <= w(max) * w(max)) {
        return target;
    }
    let n = w(sq).sqrt() as f32;
    let step = |c: f32, d: f32| (w(c) + w(d) / w(n) * w(max)) as f32;
    v3(step(current.x, x), step(current.y, y), step(current.z, z))
}

/// port: HarborCraneContainerPickup.CountdownDelay
#[crate::probe::hit]
pub fn countdown_delay(world: &mut World, e: Entity) {
    let d = dt(world);
    let done = {
        let Some(mut c) = world.get_mut::<Crane>(e) else { return };
        c.move_delay -= d;
        if c.move_delay <= 0.0 {
            c.move_delay = 0.0;
        }
        c.move_delay == 0.0
    };
    if done {
        super::cancel(world, e, super::Timer::CraneCountdownDelay);
        check_move_queue(world, e);
    }
}

/// port: HarborCraneContainerPickup.ProcessCraneMovement
#[crate::probe::hit]
pub fn process_crane_movement(world: &mut World, e: Entity) {
    let Some(mut c) = world.get::<Crane>(e).cloned() else { return };
    let Some(mv) = c.in_process else { return };
    let Some(box_e) = container_entity(world, mv.target) else { return };
    let (lock_time, speed) = {
        let d = world.resource::<super::data::CraneData>();
        (d.lock_time, d.rotation_speed)
    };
    let (max_y, size_y) = container::heights(world);
    let dt = dt(world);
    let position = crate::entity::bounds::position(world, e).unwrap_or_default();
    let rot = crate::entity::bounds::transform_rotation(world, e);
    let frame = [local(position, rot)];
    let forward = unity::rotate(rot, v3(0.0, 0.0, 1.0));
    let num = mathf::max(MIN_HEIGHT, mathf::max(mv.position.y, c.max_target_height));
    let mut num2 = num;
    let (box_pos, box_rot) = container::pose(world, box_e);
    let mut v = box_pos;
    let mut vector = with_y(v, position.y) - position;
    let mut num3 = angle_v(forward, normalized_v(vector));
    let mut grab = c.grab_local;
    let mut carry = false;
    let mut new_box_rot = None;
    match c.state {
        State::RotateToFace => {
            container::set_targeted(world, box_e, true);
            if num3 < 2.0 {
                num2 = inverse_transform_point(&frame, v3(0.0, box_pos.y + max_y, 0.0)).y;
                if (num2 - grab.y).abs() < 0.1 {
                    c.lock_on_time += dt;
                    if c.lock_on_time > lock_time {
                        c.state = State::Lift;
                        c.lock_on_time = 0.0;
                    }
                }
            }
        }
        State::Lift => {
            carry = true;
            if (num2 - grab.y).abs() < 0.1 {
                c.state = State::RotateToTarget;
            }
        }
        State::RotateToTarget => {
            carry = true;
            v = mv.position;
            vector = with_y(v, position.y) - position;
            num3 = angle_v(forward, normalized_v(vector));
            new_box_rot = Some(store(rotate_towards(box_rot, mv.rotation, speed * dt)));
            if num3 < 0.1 {
                c.state = State::Drop;
            }
        }
        State::Drop => {
            carry = true;
            v = mv.position;
            vector = with_y(v, position.y) - position;
            num2 = inverse_transform_point(&frame, mv.position).y + size_y;
            new_box_rot = Some(store(rotate_towards(box_rot, mv.rotation, speed * dt)));
            if (num2 - grab.y).abs() < 0.1 {
                c.lock_on_time += dt;
                if c.lock_on_time > lock_time {
                    c.state = State::Reset;
                    let rot = if speed > 0.0 { mv.rotation } else { new_box_rot.unwrap_or(box_rot) };
                    container::set_pose(world, box_e, mv.position, store(rot));
                    new_box_rot = None;
                    let ship = container_entity(world, c.to_parent);
                    crate::children::parenting::set_parent(world, box_e, ship, 0, true, false);                    container::set_targeted(world, box_e, false);
                    c.lock_on_time = 0.0;
                }
            }
        }
        State::Reset => {
            num2 = num;
            v = position + c.start_forward * 26.0;
            vector = with_y(v, position.y) - position;
            num3 = angle_v(forward, normalized_v(vector));
            if num3 < 0.1 {
                c.lock_on_time += dt;
                if c.lock_on_time > 5.0 {
                    c.lock_on_time = 0.0;
                    world.entity_mut(e).insert(c.clone());
                    ctx::set(world, e, BUSY, false);
                    cancel_process(world, e);
                    check_move_queue(world, e);
                    c = world.get::<Crane>(e).cloned().unwrap_or(c);
                }
            }
        }
    }
    if let Some(r) = new_box_rot {
        let (p, _) = container::pose(world, box_e);
        container::set_pose(world, box_e, p, r);
    }
    container::toggle_hurt_collider(world, box_e, c.state == State::Drop);
    let to = unity::look_rotation(normalized_v(vector), UP);
    let rot = store(rotate_towards(rot, to, 5.0 * dt));
    let z = distance(with_y(v, position.y), position);
    grab = move_towards(grab, v3(0.0, num2, z), dt * 2.0);
    c.grab_local = grab;
    write(world, e, c, rot);
    tower::place_crane_grab(world, e);
    if carry && let Some(c) = world.get::<Crane>(e) {
        let tower = tower_position(world, e, c);
        container::set_position(world, box_e, tower - UP * size_y);
    }
    tower::update_arm(world, e);
    let ship = world.get::<Crane>(e).and_then(|c| container_entity(world, c.to_parent));
    if ship.is_none_or(|s| ctx::has(world, s, RESERVED1)) {
        return;
    }
    left_harbor(world, e, box_e, position, num);
}

/// The ship left: the queued containers and the carried one (unless set down) killed, the crane
/// snapped back to `startForward`, not Busy, the movement cancelled.
fn left_harbor(world: &mut World, e: Entity, box_e: Entity, position: PVec3, num: f32) {
    let Some(mut c) = world.get::<Crane>(e).cloned() else { return };
    for m in &c.moves {
        if let Some(x) = container_entity(world, m.target) {
            crate::entity::kill::kill(world, x);
        }
    }
    if world.get_entity(box_e).is_ok() && c.state != State::Reset {
        crate::entity::kill::kill(world, box_e);
    }
    let v = position + c.start_forward * 26.0;
    let vector = with_y(v, position.y) - position;
    let z = distance(with_y(v, position.y), position);
    let rot = store(unity::look_rotation(normalized_v(vector), UP));
    c.grab_local = v3(0.0, num, z);
    write(world, e, c, rot);
    tower::place_crane_grab(world, e);
    tower::update_arm(world, e);
    ctx::set_local(world, e, BUSY, false);
    world.entity_mut(e).insert(crate::entity::NetworkDirty);
    cancel_process(world, e);
}

/// The crane's state and rotation into the entity; `SendNetworkUpdate`.
fn write(world: &mut World, e: Entity, c: Crane, rot: Quat) {
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    crate::children::parenting::set_pose(world, e, pos, rot);
    if let Some(mut t) = world.get_mut::<crate::item_physics::net_position::PositionTick>(e) {
        t.changed = true;
    }
    world.entity_mut(e).insert((c, crate::entity::NetworkDirty));
}
