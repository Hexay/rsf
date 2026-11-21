//! `BaseFirework` / `RepeatingFirework` (mortars, pattern boomers, roman candles, volcanoes): heat
//! lights the fuse (`OnAttacked` → `StaggeredTryLightFuse`), it burns, fires and goes out, and the
//! spent firework is removed. Not ported: `Ignite` from a torch, pattern designs.

use std::collections::HashSet;

use bevy_ecs::prelude::*;

use super::flags::{self, ON, RESERVED8};
use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::entity::groups::switch_group;
use crate::entity::net_cached::with_query;
use crate::entity::network::send_network_group_change;
use crate::entity::regroup::grid_group;
use crate::entity::rpc::rpc_to_group;
use crate::entity::visibility::GLOBAL_GROUP;
use crate::entity::{Networkable, kill};
use crate::sim::SimTime;
use crate::truth::firework::FireworkFields;
use crate::truth::{Prefabs, StringPool};

/// `BaseEntity.Flags.OnFire`: lit, the fuse burning.
const ON_FIRE: i32 = 0x4;
/// `BaseFirework.maxActiveFireworks`.
const MAX_ACTIVE: usize = 25;
/// `StaggeredTryLightFuse`'s retry while too many burn.
const RETRY: f32 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Staggered,
    LightFuse,
    Begin,
    Fire,
    Exhausted,
    Cleanup,
}

/// A firework's pending `Invoke`s and `RepeatingFirework.numFired`.
#[derive(Component, Debug, Clone, Default)]
pub struct Firework {
    pending: Vec<(f32, Step)>,
    fired: i32,
}

/// `BaseFirework._activeFireworks`.
#[derive(Resource, Debug, Default)]
struct Active(HashSet<Entity>);

fn fields(world: &World, e: Entity) -> Option<FireworkFields> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.fields.base.firework.clone()
}

fn invoke(world: &mut World, e: Entity, step: Step, delay: f32) {
    let at = world.resource::<SimTime>().seconds() + delay;
    // Unity's `Invoke` queues another call; it never replaces a pending one.
    let mut f = world.get::<Firework>(e).cloned().unwrap_or_default();
    f.pending.push((at, step));
    world.entity_mut(e).insert(f);
}

fn cancel(world: &mut World, e: Entity, step: Step) {
    if let Some(mut f) = world.get_mut::<Firework>(e) {
        f.pending.retain(|(_, s)| *s != step);
    }
}

fn active(world: &mut World) -> Mut<'_, Active> {
    if !world.contains_resource::<Active>() {
        world.init_resource::<Active>();
    }
    world.resource_mut::<Active>()
}

/// port: BaseFirework.OnAttacked — after the damage, heat lights it.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &HitInfo) {
    if world.get_entity(e).is_ok() && fields(world, e).is_some() && info.damage_types.has(damage::HEAT) {
        staggered_try_light_fuse(world, e);
    }
}

/// port: BaseFirework.StaggeredTryLightFuse — a firework that limits the active count waits
/// (lit) while `maxActiveFireworks` burn, else joins them; the fuse lights 0.1–0.3 s later.
#[crate::probe::hit]
fn staggered_try_light_fuse(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else { return };
    let lit = flags::has(world, e, ON_FIRE);
    if flags::has(world, e, RESERVED8) || (lit && active(world).0.contains(&e)) {
        return;
    }
    if f.limit_active_count {
        if active(world).0.len() >= MAX_ACTIVE {
            flags::set(world, e, ON_FIRE, true);
            return invoke(world, e, Step::Staggered, RETRY);
        }
        active(world).0.insert(e);
        flags::set_local(world, e, ON_FIRE, false);
    }
    let delay = crate::rand::range(world, "BaseFirework.StaggeredTryLightFuse", 0.1, 0.3);
    invoke(world, e, Step::LightFuse, delay);
}

/// `SendNetworkUpdate_Flags`.
fn send_flags(world: &mut World, e: Entity) {
    let f = flags::get(world, e);
    crate::guns::broadcast::send_flags(world, e, f);
}

/// port: BaseEntity.EnableGlobalBroadcast — the firework's: global group while it burns, its cell after.
#[crate::probe::hit]
fn global_broadcast(world: &mut World, e: Entity, on: bool) {
    let group = if on { GLOBAL_GROUP } else { grid_group(world, e) };
    if switch_group(world, e, group) {
        send_network_group_change(world, e);
    }
}

/// port: BaseFirework.TryLightFuse — lit (`SendNetworkUpdate`), broadcast to everyone, `Begin`
/// after the fuse; no pickup, no saving.
#[crate::probe::hit]
fn try_light_fuse(world: &mut World, e: Entity, f: &FireworkFields) {
    if flags::has(world, e, RESERVED8) || flags::has(world, e, ON_FIRE) {
        return;
    }
    flags::set(world, e, ON_FIRE, true);
    global_broadcast(world, e, true);
    invoke(world, e, Step::Begin, f.fuse_length);
}

/// port: BaseFirework.Begin — burning (On); a repeating one fires at
/// once and every `timeBetweenRepeats` instead of going out after `activityLength`.
/// port: RepeatingFirework.Begin
#[crate::probe::hit]
fn begin(world: &mut World, e: Entity, f: &FireworkFields) {
    flags::set_local(world, e, ON_FIRE, false);
    flags::set_local(world, e, ON, true);
    send_flags(world, e);
    match f.repeats {
        Some(_) => invoke(world, e, Step::Fire, 0.0),
        None => invoke(world, e, Step::Exhausted, f.activity_length),
    }
}

/// port: RepeatingFirework.SendFire — `RPCFire` to its group; the last repeat exhausts it.
#[crate::probe::hit]
fn send_fire(world: &mut World, e: Entity, f: &FireworkFields) {
    let Some((every, max)) = f.repeats else { return };
    let name = world.resource::<StringPool>().get("RPCFire");
    rpc_to_group(world, e, name, Vec::new());
    let fired = world.get_mut::<Firework>(e).map_or(max, |mut w| {
        w.fired += 1;
        w.fired
    });
    if fired >= max {
        if let Some(mut w) = world.get_mut::<Firework>(e) {
            w.fired = 0;
        }
        on_exhausted(world, e, f);
    } else {
        invoke(world, e, Step::Fire, every);
    }
}

/// port: BaseFirework.OnExhausted — spent (Reserved8, out), back in its cell, removed after
/// `corpseDuration`.
#[crate::probe::hit]
fn on_exhausted(world: &mut World, e: Entity, f: &FireworkFields) {
    flags::set_local(world, e, RESERVED8, true);
    flags::set_local(world, e, ON_FIRE, false);
    flags::set_local(world, e, ON, false);
    global_broadcast(world, e, false);
    send_flags(world, e);
    cancel(world, e, Step::Fire);
    invoke(world, e, Step::Cleanup, f.corpse_duration);
    active(world).0.remove(&e);
}

/// Per frame: the fireworks' invokes now due, in net id then time order.
pub fn tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, f32, Entity, Step)> = Vec::new();
    with_query::<(Entity, &Networkable, &mut Firework), (), _>(world, |q, world| {
        for (e, n, mut f) in q.iter_mut(world) {
            f.pending.retain(|&(at, s)| {
                let fire = at <= now;
                if fire {
                    due.push((n.id.0, at, e, s));
                }
                !fire
            });
        }
    });
    due.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    for (_, _, e, step) in due {
        let Some(f) = world.get_entity(e).ok().and_then(|_| fields(world, e)) else { continue };
        match step {
            Step::Staggered => staggered_try_light_fuse(world, e),
            Step::LightFuse => try_light_fuse(world, e, &f),
            Step::Begin => begin(world, e, &f),
            Step::Fire => send_fire(world, e, &f),
            Step::Exhausted => on_exhausted(world, e, &f),
            Step::Cleanup => {
                active(world).0.remove(&e);
                kill::kill(world, e);
            }
        }
    }
}
