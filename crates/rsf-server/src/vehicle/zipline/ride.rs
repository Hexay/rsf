//! `ZiplineMountable`: eased from the player's hands to the line, then along it until its end or something in the way.
//! State: [`Rides`], a field of `net_cached::Caches`, in the order the rides began (`Update` runs them so).

use bevy_ecs::prelude::*;
use rsf_physics::library::PartShape;
use rsf_physics::{ColliderRef, Quat, Vec3};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, ZiplineMountable};

use super::{FORWARD, ZiplineTimer, at, float, targets::MASK, wire, with_y};
use crate::base::flags::{self, BUSY, RESERVED1, RESERVED2};
use crate::deployable::ctx;
use crate::determinism::start;
use crate::entity::invoke::Invoke;
use crate::entity::player::{Player, buttons};
use crate::entity::{NetId, NetIndex, bounds, invoke_lockstep};
use crate::math::mathf::{clamp, move_towards};
use crate::math::unity::{add_v, distance_v, dot_v, lerp, lerp_v, normalized_v, rotate, scale_v, sub_v};
use crate::physics::game_port::{TriggerInteraction, overlap_sphere};
use crate::vehicle::dismount::dismount_all_players;
use crate::vehicle::dismount_pos::get_dismount_position;
use crate::vehicle::mount::mounted_on;
use crate::vehicle::vine::place;

/// `ZiplineMountable`'s server fields.
#[derive(Debug, Clone)]
pub struct Ride {
    line: Vec<Vec3>,
    additive_value: f32,
    current_travel_distance: f32,
    /// `Time.time` at `mountTime = 0`
    mounted_at: f32,
    has_ended: bool,
    ignore_colliders: Vec<ColliderRef>,
    last_safe_position: Vec3,
    start: (Vec3, Quat),
    end: (Vec3, Quat),
    elapsed_move_time: f32,
    is_animating_in: bool,
}

pub type Rides = Vec<(Entity, Ride)>;

fn rides(world: &World) -> &Rides {
    &world.resource::<NetIndex>().1.ziplines
}

fn rides_mut(world: &mut World) -> &mut Rides {
    &mut world.resource_mut::<NetIndex>().into_inner().1.ziplines
}

pub fn ride(world: &World, e: Entity) -> Option<&Ride> {
    rides(world).iter().find(|r| r.0 == e).map(|r| &r.1)
}

fn ride_mut(world: &mut World, e: Entity) -> Option<&mut Ride> {
    rides_mut(world).iter_mut().find(|r| r.0 == e).map(|r| &mut r.1)
}

/// port: ZiplineMountable.SetDestination
#[crate::probe::hit]
pub fn set_destination(world: &mut World, e: Entity, line: Vec<Vec3>, line_start: Vec3, line_start_rot: Quat) {
    let start = (at(world, e), bounds::rotation_of(world, e));
    let mut ignore = Vec::new();
    overlap_sphere(world, start.0, 6.0, &mut ignore, MASK, TriggerInteraction::Ignore);
    let mounted_at = start::time(world);
    let ride = Ride {
        line,
        additive_value: 0.0,
        current_travel_distance: 0.0,
        mounted_at,
        has_ended: false,
        ignore_colliders: ignore,
        last_safe_position: start.0,
        start,
        end: (line_start, line_start_rot),
        elapsed_move_time: 0.0,
        is_animating_in: true,
    };
    rides_mut(world).push((e, ride));
    invoke_lockstep::invoke(world, e, Invoke::Zipline(ZiplineTimer::MovePlayerToPosition), 0.0);
}

fn eased(world: &World, e: Entity, curve: &str, t: f32) -> f32 {
    let keys: Vec<[f32; 4]> = super::field(world, e, curve).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    rsf_farm::curve::evaluate(&keys, t)
}

/// port: ZiplineMountable.MovePlayerToPosition
#[crate::probe::hit]
pub fn move_player_to_position(world: &mut World, e: Entity) {
    let dt = start::delta(world);
    let Some(r) = ride_mut(world, e) else { return };
    r.elapsed_move_time += dt;
    let (elapsed, start, end) = (r.elapsed_move_time, r.start, r.end);
    let t = clamp(elapsed / float(world, e, "MountEaseInTime"), 0.0, 1.0);
    let position = lerp_v(start.0, end.0, eased(world, e, "MountPositionCurve", t));
    let rotation = lerp(start.1, end.1, eased(world, e, "MountRotationCurve", t));
    place(world, e, position, rotation);
    if t >= 1.0 {
        let now = start::time(world);
        flags::set(world, e, RESERVED2, true);
        if let Some(r) = ride_mut(world, e) {
            r.is_animating_in = false;
            r.mounted_at = now;
        }
        invoke_lockstep::cancel(world, e, Invoke::Zipline(ZiplineTimer::MovePlayerToPosition));
    }
}

/// Every ride's `Update`.
pub fn frame(world: &mut World) {
    if rides(world).is_empty() || start::delta(world) <= 0.0 {
        return;
    }
    let all: Vec<Entity> = rides(world).iter().map(|r| r.0).collect();
    for e in all {
        update(world, e);
    }
}

/// port: ZiplineMountable.Update
#[crate::probe::hit]
fn update(world: &mut World, e: Entity) {
    let Some(r) = ride(world, e).filter(|r| !r.is_animating_in && !r.has_ended) else { return };
    let ease = clamp((start::time(world) - r.mounted_at) / float(world, e, "SpeedUpTime"), 0.0, 1.0);
    let speed = f64::from(float(world, e, "MoveSpeed")) + f64::from(r.additive_value) * f64::from(float(world, e, "ForwardAdditive"));
    let step = (speed * f64::from(ease) * f64::from(world.resource::<crate::sim::SimTime>().smooth_delta())) as f32;
    let travelled = r.current_travel_distance + step;
    let next = process_bezier_movement(&r.line, travelled);
    let (end, past_end) = (line_end_point(&r.line), dismount_end_point(&r.line));
    if let Some(r) = ride_mut(world, e) {
        r.current_travel_distance = travelled;
    }
    let turn = bounds::rotation_of(world, e);
    if let Some(other) = blocker(world, e, next, step) {
        if let Some(other) = other {
            end_zipline(world, other);
        }
        back_to_safety(world, e);
        return end_zipline(world, e);
    }
    if distance_v(next, end) < 0.1 {
        place(world, e, past_end, turn);
        if let Some(r) = ride_mut(world, e) {
            r.has_ended = true;
        }
        return;
    }
    let now = at(world, e);
    if ride(world, e).is_some_and(|r| distance_v(r.last_safe_position, now) > 0.5)
        && can_dismount(world, e)
        && let Some(r) = ride_mut(world, e)
    {
        r.last_safe_position = now;
    }
    let ahead = normalized_v(sub_v(next, with_y(now, next.y)));
    let to = lerp_v(now, next, start::delta(world) * 12.0);
    let turn = if ahead == Vec3::ZERO { turn } else { crate::math::unity::look_rotation(ahead, Vec3::UP) };
    place(world, e, to, turn);
}

fn can_dismount(world: &mut World, e: Entity) -> bool {
    mounted_on(world, e).is_some_and(|p| get_dismount_position(world, e, p).is_some())
}

/// `lastSafePosition`, where the rider can't get off here.
fn back_to_safety(world: &mut World, e: Entity) {
    if !can_dismount(world, e)
        && let Some(safe) = ride(world, e).map(|r| r.last_safe_position)
    {
        let turn = bounds::rotation_of(world, e);
        place(world, e, safe, turn);
    }
}

/// `Update`'s sweep: what ends the ride, `Some(Some(_))` for another rider's zipline.
/// TODO(exact): with several in the way, PhysX's order says whether the other rider falls too.
fn blocker(world: &World, e: Entity, next: Vec3, step: f32) -> Option<Option<Entity>> {
    let phys = world.get_resource::<crate::physics::Physics>()?;
    let id = ctx::prefab(world, e).map_or(0, |p| p.id);
    let height = phys.library.prefab(id).into_iter().flatten().find_map(|p| match p.shape {
        PartShape::Capsule { height, .. } => Some(height),
        _ => None,
    })?;
    let low = with_y(next, (f64::from(next.y) - f64::from(height) * f64::from(0.6f32)) as f32);
    let game = phys.game();
    let mask = game.handle_ignore_collision(next, game.handle_ignore_collision(low, MASK));
    let dir = rotate(bounds::rotation_of(world, e), FORWARD);
    let ignored = &ride(world, e)?.ignore_colliders;
    for (c, owner) in phys.world.capsule_cast_all(low, next, 0.5, dir, step, &rsf_physics::QueryFilter::mask(mask)) {
        let owner = world.resource::<NetIndex>().0.get(&NetId(owner)).copied();
        if owner == Some(e) ||ignored.contains(&c) || is_power_line(world, phys, c) || owner.is_some_and(|o| ctx::is(world, o, "TreeEntity")) {
            continue;
        }
        return Some(owner.filter(|&o| ctx::is(world, o, "ZiplineMountable")));
    }
    None
}

/// `GetComponentInParent<PowerlineNode>`: a map placement of autospawn/decor/powerline.
/// TODO(exact): that every prefab there has the component is read off the folder, not dumped.
fn is_power_line(world: &World, phys: &crate::physics::Physics, c: ColliderRef) -> bool {
    let pool = world.resource::<crate::truth::StringPool>();
    phys.world.placement_prefab(c).is_some_and(|id| pool.name(id).contains("/autospawn/decor/powerline/"))
}

/// port: ZiplineMountable.ProcessBezierMovement
#[crate::probe::hit]
fn process_bezier_movement(line: &[Vec3], distance: f32) -> Vec3 {
    let mut passed = 0.0;
    for w in line.windows(2) {
        let length = distance_v(w[0], w[1]);
        if passed + length > distance {
            let part = (f64::from(distance) - f64::from(passed)) / f64::from(length);
            return lerp_v(w[0], w[1], clamp(part as f32, 0.0, 1.0));
        }
        passed += length;
    }
    line_end_point(line)
}

/// port: ZiplineMountable.GetLineEndPoint
#[crate::probe::hit]
fn line_end_point(line: &[Vec3]) -> Vec3 {
    line.last().copied().unwrap_or(Vec3::ZERO)
}

/// `GetLineEndPoint(applyDismountOffset: true)`
fn dismount_end_point(line: &[Vec3]) -> Vec3 {
    let [.., before, last] = line else { return line_end_point(line) };
    add_v(*last, scale_v(normalized_v(sub_v(*before, *last)), 1.5))
}

/// port: ZiplineMountable.GetNextLinePoint
#[crate::probe::hit]
fn next_line_point(line: &[Vec3], position: Vec3, forward: Vec3) -> Vec3 {
    let toward = |p: Vec3| dot_v(forward, normalized_v(sub_v(p, position)));
    let next = line.windows(3).find(|w| toward(w[2]) > 0.0 && toward(w[0]) < 0.0);
    next.map_or_else(|| line_end_point(line), |w| w[2])
}

/// port: ZiplineMountable.PlayerServerInput
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity, e: Entity) {
    let Some(r) = ride(world, e) else { return };
    if r.has_ended {
        back_to_safety(world, e);
        return end_zipline(world, e);
    }
    let position = at(world, e);
    let forward = rotate(bounds::rotation_of(world, e), FORWARD);
    let falls = next_line_point(&r.line, position, forward).y < position.y + 0.1;
    let held = world.get::<Player>(player).is_some_and(|p| p.buttons.0 & buttons::FORWARD != 0);
    let to = if falls && held { 1.0 } else { 0.0 };
    let rate = world.resource::<crate::config::ServerConfig>().tickrate as f32 * if to > 0.0 { 4.0 } else { 2.0 };
    let value = move_towards(r.additive_value, to, rate);
    if let Some(r) = ride_mut(world, e) {
        r.additive_value = value;
    }
    flags::set(world, e, RESERVED1, value > 0.5);
}

/// port: ZiplineMountable.EndZipline
#[crate::probe::hit]
fn end_zipline(world: &mut World, e: Entity) {
    dismount_all_players(world, e);
}

/// port: ZiplineMountable.OnPlayerDismounted
#[crate::probe::hit]
pub fn on_player_dismounted(world: &mut World, e: Entity) {
    if ctx::is(world, e, "ZiplineMountable") {
        crate::entity::kill::kill(world, e);
    }
}

/// port: ZiplineMountable.OnFlagsChanged — no longer `Busy`: gone.
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    if old & BUSY != 0 && new & BUSY == 0 {
        on_player_dismounted(world, e);
    }
}

pub fn do_server_destroy(world: &mut World, e: Entity) {
    if ride(world, e).is_some() {
        rides_mut(world).retain(|r| r.0 != e);
    }
}

/// port: ZiplineMountable.AntiHackVelocity
#[crate::probe::hit]
pub fn antihack_velocity(world: &World, e: Entity) -> f32 {
    float(world, e, "MoveSpeed") + float(world, e, "ForwardAdditive")
}

/// port: ZiplineMountable.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(r) = ride(world, e) {
        msg.zipline_mountable.get_or_insert_with(|| Box::new(ZiplineMountable::default())).line_points = r.line.iter().map(wire).collect();
    }
}

