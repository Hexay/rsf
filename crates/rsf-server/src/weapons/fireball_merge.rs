//! `FireBall.UpdateIsStationary`'s merge: a fireball coming to rest next to mergeable fireballs
//! (within 0.5 m) stops them merging and adds a quarter of their time left to its life. Vanilla
//! bug kept: `fireBall.Invoke(Extinguish, 1f)` binds the merging fireball's own `Extinguish`
//! (only queued on the other's list), so the merging one goes out 1 s later and the others live
//! on (det-invokes: 4865 merges at f383 and is extinguished at f415; 4864 lives to its own due).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::{EXTINGUISH, FireBall};
use crate::entity::invoke_handler::{InvokeHandler, invoke_randomized};
use crate::sim::SimTime;

/// `Vis.Colliders`' layer mask (Debris).
const MERGE_MASK: i32 = 512;
const MERGE_RADIUS: f32 = 0.5;

/// `Time.realtimeSinceStartup`.
pub(super) fn realtime(world: &World) -> f32 {
    crate::sim::real_time(world, crate::determinism::start::time(world))
}

/// port: FireBall.MaxLifeTime
#[crate::probe::hit]
fn max_life_time(f: &FireBall) -> f32 {
    f.fields.life_time.1 * 2.5
}

/// port: FireBall.TimeLeft
#[crate::probe::hit]
fn time_left(world: &World, f: &FireBall) -> f32 {
    (f.death_time - realtime(world)).max(0.0)
}

/// port: FireBall.CanMerge
#[crate::probe::hit]
fn can_merge(world: &World, e: Entity) -> bool {
    world.get::<FireBall>(e).is_some_and(|f| f.can_merge && time_left(world, f) < max_life_time(f) * 0.8)
}

/// `Invoke(Extinguish, delay)`: on the lockstep list, else the fireball's own timer.
fn extinguish_in(world: &mut World, e: Entity, delay: f32) {
    if world.contains_resource::<InvokeHandler>() {
        invoke_randomized(world, e, EXTINGUISH, delay, -1.0, 0.0);
    } else {
        let now = world.resource::<SimTime>().seconds();
        if let Some(mut f) = world.get_mut::<FireBall>(e) {
            f.die_at = now + delay;
        }
    }
}

/// port: FireBall.AddLife — vanilla bug kept: the realtime `deathTime` plus the amount, clamped
/// to `MaxLifeTime`, is passed as `Extinguish`'s delay and stored as `deathTime`.
#[crate::probe::hit]
fn add_life(world: &mut World, e: Entity, amount: f32) {
    let Some(f) = world.get::<FireBall>(e) else { return };
    let time = (f.death_time + amount).clamp(0.0, max_life_time(f));
    extinguish_in(world, e, time);
    if let Some(mut f) = world.get_mut::<FireBall>(e) {
        f.death_time = time;
    }
}

/// port: FireBall.UpdateIsStationary (its merge, on becoming stationary)
#[crate::probe::hit]
pub(super) fn merge(world: &mut World, e: Entity, pos: PVec3) {
    if !can_merge(world, e) {
        return;
    }
    for other in crate::weapons::explosive::radius::vis_entities(world, pos, MERGE_RADIUS, MERGE_MASK) {
        if other == e || !can_merge(world, other) {
            continue;
        }
        tracing::debug!(target: "rsf_server::weapons", "fireball merge f{} {e:?} takes {other:?} at {pos:?}", world.resource::<SimTime>().frame);
        let Some(mut o) = world.get_mut::<FireBall>(other) else { continue };
        o.can_merge = false;
        let left = world.get::<FireBall>(other).map_or(0.0, |f| time_left(world, f));
        add_life(world, e, left * 0.25);
        // after AddLife's: ours keeps one Extinguish per fireball, and this one is due first
        extinguish_in(world, e, 1.0);
    }
}
