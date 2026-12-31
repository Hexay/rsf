//! `BasePlayer.SetServerFall` / `ServerFall`: a sleeping or incapacitated player drops onto what
//! is under it — a sphere cast, else a ray, within this step's fall distance; nothing in reach:
//! it falls that far and tries again next invoke.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3 as PVec3, v3};

use super::invoke_handler::{self, InvokeHandler, Key};
use super::player::{Player, flags};
use super::{NetworkDirty, Transform, player_flags};
use crate::combat::state::is_dead;
use crate::npc::Npc;

/// `ServerFall`'s layer mask.
const MASK: i32 = 1_537_286_401;
/// `fallTickRate`; off lockstep, `InvokeRandomized`'s ±10 % jitter is taken at its mean.
const TICK: f32 = 0.1;
pub const METHOD: &str = "BasePlayer.ServerFall";
/// `GetHeight(ducked: true) * 0.5`.
const HALF_DUCKED: f32 = 1.1 * 0.5;
/// `Physics.gravity.y`.
const GRAVITY: f32 = -9.81;

/// The running `ServerFall` invoke: `lastFallTime`, `fallVelocity` and its next run (`Time.time`);
/// `None` = lockstep's `InvokeHandler` runs it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fall {
    last: f32,
    velocity: f32,
    next: Option<f32>,
}

impl Fall {
    /// `lastFallTime`.
    pub fn last(&self) -> f32 {
        self.last
    }
}

fn fall(world: &World, e: Entity) -> Option<Fall> {
    world.get::<Player>(e).map_or_else(|| world.get::<Npc>(e)?.fall, |p| p.fall)
}

fn set_fall(world: &mut World, e: Entity, fall: Option<Fall>) {
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.fall = fall;
    } else if let Some(mut n) = world.get_mut::<Npc>(e) {
        n.fall = fall;
    }
}

/// port: BasePlayer.SetServerFall — on: the flag and the invoke (first run this step), falling
/// at `estimatedVelocity.y`; off: both cancelled.
#[crate::probe::hit]
pub fn set_server_fall(world: &mut World, e: Entity, on: bool) {
    let on = on && crate::conn::convars::flag(world, "server.playerserverfall", true);
    let now = crate::determinism::start::time(world);
    let vy = super::estimated::get(world, e).velocity.y;
    let handled = world.contains_resource::<InvokeHandler>();
    let Some(f) = player_flags::get(world, e) else { return };
    if !on {
        set_fall(world, e, None);
        player_flags::put(world, e, f & !flags::SERVER_FALL);
        if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
            h.cancel_running(Key::named(e, METHOD));
        }
    } else if fall(world, e).is_none() {
        player_flags::put(world, e, f | flags::SERVER_FALL);
        set_fall(world, e, Some(Fall { last: now - TICK, velocity: vy, next: (!handled).then_some(now) }));
        if handled {
            invoke_handler::invoke_randomized(world, e, METHOD, 0.0, TICK, TICK * 0.1);
        }
    }
}

/// The due `ServerFall` invokes on ours' clock, in net-id order, in `InvokeHandler.LateUpdate`'s
/// slot: a respawn's delay-0 first run lands in its own frame.
pub fn update(world: &mut World) {
    let invoke_now = crate::determinism::start::time(world);
    type Sleeper = (Entity, Option<&'static Player>, Option<&'static Npc>, &'static super::Networkable);
    let mut due: Vec<(u64, Entity)> = super::net_cached::with_query::<Sleeper, Or<(With<Player>, With<Npc>)>, _>(world, |q, w| {
        let is_due = |fall: Option<Fall>| fall.and_then(|f| f.next).is_some_and(|next| next <= invoke_now);
        let falling = q.iter(w).filter(|(_, p, npc, _)| is_due(p.map_or_else(|| npc.and_then(|n| n.fall), |p| p.fall)));
        falling.map(|(e, _, _, n)| (n.id.0, e)).collect()
    });
    due.sort_unstable();
    for (_, e) in due {
        server_fall(world, e);
    }
}

/// port: BasePlayer.ServerFall
#[crate::probe::hit]
pub(super) fn server_fall(world: &mut World, e: Entity) {
    let now = world.resource::<crate::sim::SimTime>().seconds();
    let time = crate::determinism::start::time(world);
    let Some(f) = player_flags::get(world, e) else { return };
    let parented = world.get::<Player>(e).map_or_else(|| super::networkable_port::has_parent(world, e), |p| p.parent.is_some());
    if is_dead(world, e) || parented || f & (flags::SLEEPING | crate::combat::wounded::INCAPACITATED) == 0 {
        land(world, e);
        return;
    }
    let Some(mut fall) = fall(world, e) else { return };
    // Gotcha: on the invoke's clock, not ours: the first run (delay 0) sees Time.time - lastFallTime = 0.1.
    let at = fall.next.unwrap_or(time);
    let num = at - fall.last;
    fall.last = at;
    fall.next = fall.next.map(|n| n + TICK);
    fall.velocity += GRAVITY * 2.5 * 0.5 * num;
    let num5 = (fall.velocity * num).abs();
    let position: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    let radius = crate::emit::live::getters::player_radius(world);
    let vector = position + PVec3::UP * (radius + HALF_DUCKED);
    let mut to = position;
    let landed = match cast(world, vector, num5, radius) {
        Some(Cast::Sphere(d)) => {
            if d > HALF_DUCKED {
                to = to + -PVec3::UP * (d - HALF_DUCKED);
            }
            true
        }
        Some(Cast::Ray(d)) => {
            if d > HALF_DUCKED - radius {
                to = to + -PVec3::UP * (d - HALF_DUCKED - radius);
            }
            true
        }
        None => false,
    };
    if landed {
        land(world, e);
        crate::combat::fall::apply_fall_damage_from_velocity(world, e, fall.velocity);
        super::estimated::update(world, e, to, to, num);
    } else {
        to = to + -PVec3::UP * num5;
        set_fall(world, e, Some(fall));
        super::estimated::update(world, e, position, to, num);
        if crate::item_physics::live_water::test(world, to, true, true, Some(e)) || inside_terrain(world, to) {
            land(world, e);
        }
    }
    if !is_dead(world, e) {
        move_position(world, e, to, now);
    }
}

enum Cast {
    Sphere(f32),
    Ray(f32),
}

/// `ServerFall`'s SphereCast, else its Raycast, down from `vector` (`HandleIgnoreCollision` at
/// both ends). Without a terrain collider (no physics bake) it stands where it is.
fn cast(world: &World, vector: PVec3, num5: f32, radius: f32) -> Option<Cast> {
    let Some(phys) = world.get_resource::<crate::physics::Physics>().filter(|p| p.world.terrain().is_some()) else {
        return Some(Cast::Sphere(HALF_DUCKED));
    };
    let game = phys.game();
    let mut mask = game.handle_ignore_collision(vector, MASK);
    mask = game.handle_ignore_collision(vector + -PVec3::UP * (num5 + HALF_DUCKED), mask);
    let filter = QueryFilter::mask(mask);
    let down = v3(0.0, -1.0, 0.0);
    if let Some(h) = phys.world.spherecast(vector, down, radius, num5 + HALF_DUCKED, &filter) {
        return Some(Cast::Sphere(h.distance));
    }
    phys.world.raycast(vector, down, num5 + radius + HALF_DUCKED, &filter).map(|h| Cast::Ray(h.distance))
}

/// `AntiHack.TestInsideTerrain`, printing its console line on a hit.
fn inside_terrain(world: &mut World, p: PVec3) -> bool {
    let Some(phys) = world.get_resource::<crate::physics::Physics>().cloned() else {
        return false;
    };
    let cfg = world.get_resource_or_init::<super::antihack::AntiHackConfig>().0.clone();
    let env = super::antihack_env::ServerEnv::snapshot(world);
    let inside = rsf_antihack::terrain::test_inside_terrain(&cfg, &phys.world, &env, p);
    inside.inspect(super::antihack_log::inside_terrain).is_some()
}

/// `SetServerFall(false)` from inside the invoke: the flag change goes out as a network update.
fn land(world: &mut World, e: Entity) {
    set_server_fall(world, e, false);
    world.entity_mut(e).insert(NetworkDirty);
}

/// port: BasePlayer.MovePosition(Vector3,bool) — `forceUpdateTriggers: false`; `NetworkPositionTick`
/// (`super::position_tick`) sends an EntityPosition and starts the 5 s group invoke.
#[crate::probe::hit]
fn move_position(world: &mut World, e: Entity, to: PVec3, now: f32) {
    if let Some(mut ah) = world.get_mut::<super::antihack::AntiHack>(e) {
        ah.state.teleport(to);
    }
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = to.into();
    }
    super::tick_history::record(world, e);
    super::colliders::move_colliders(world, e);
    super::player_grid::move_player(world, e);
    if super::position_tick::tick(world, e) {
        super::network::send_network_update_position(world, e);
        super::network::try_schedule_group_update(&mut world.entity_mut(e), now);
    }
}
