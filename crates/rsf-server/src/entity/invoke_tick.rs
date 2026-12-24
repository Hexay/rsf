//! `InvokeHandlerBase<T>.LateUpdate` for both lockstep handlers ([`InvokeHandler`] on `Time.time`,
//! `super::invoke_fixed`'s on `Time.fixedTime`).

use bevy_ecs::prelude::*;

use super::invoke_handler::InvokeHandler;
use crate::determinism::census::{DO_TICK, InvokeOrder, census_key};

/// One `InvokeHandlerBase<T>` singleton: its list and `GetTime`.
pub trait Handler: Resource + bevy_ecs::component::Component<Mutability = bevy_ecs::component::Mutable> {
    /// `InvokeHandler`'s own: the census orders and draws its rows (det-invokes.txt keys them by
    /// handler) and the world check takes its NetworkPositionTick poses.
    const CENSUS: bool;
    fn list(&self) -> &InvokeHandler;
    fn list_mut(&mut self) -> &mut InvokeHandler;
    fn time(world: &World) -> f32;
    /// tools/tap InvokeOrder's one normalize, before the first DoTick from the start frame.
    fn normalize(world: &mut World, time: f32);
}

impl Handler for InvokeHandler {
    const CENSUS: bool = true;
    fn list(&self) -> &InvokeHandler {
        self
    }
    fn list_mut(&mut self) -> &mut InvokeHandler {
        self
    }
    fn time(world: &World) -> f32 {
        crate::determinism::start::time(world)
    }
    fn normalize(world: &mut World, time: f32) {
        crate::determinism::start_list::normalize(world, time);
    }
}

/// `InvokeHandler.LateUpdate`, then `InvokeHandlerFixedTime`'s (both -1275; det-invokes.txt logs
/// them in this order). Unity gives a handler created inside a LateUpdate its first one next frame.
pub fn late_update_handlers(world: &mut World) {
    let fixed = super::invoke_fixed::created(world);
    late_update::<InvokeHandler>(world);
    if fixed {
        late_update::<super::invoke_fixed::InvokeHandlerFixedTime>(world);
    }
    let gone = world.get_resource_mut::<InvokeHandler>().and_then(|mut h| h.destroyed.take());
    for e in gone.into_iter().flatten() {
        on_destroy(world, e);
    }
}

/// The frame's invokes start: an object one of them destroys stays until they are done.
pub fn begin_invokes(world: &mut World) {
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.destroyed = Some(Vec::new());
    }
}

/// `Object.Destroy` of `e`'s GameObject (no server prefab is pooled: Poolable is an IClientComponent). Unity runs
/// it after the current pass: one from Update or FixedUpdate is null in this frame's DoTick (det-build-siege
/// f969), one from an invoke is not, so a due repeat of it still draws its jitter (det-critters f128).
/// TODO(exact): a coroutine's kill counts as Update's; not seen in a recording.
pub fn destroy_object(world: &mut World, e: Entity) {
    let deferred = world.get_resource_mut::<InvokeHandler>().is_some_and(|mut h| h.destroyed.as_mut().map(|d| d.push(e)).is_some());
    if !deferred {
        on_destroy(world, e);
    }
    world.despawn(e);
}

/// BaseAIBrain.OnDestroy's `StopMovementTick`.
fn on_destroy(world: &mut World, e: Entity) {
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.cancel_running(super::invoke_handler::Key::named(e, crate::npc::brain::TICK_MOVEMENT));
    }
}

#[crate::probe::hit]
/// port: InvokeHandlerBase.LateUpdate
pub fn late_update<H: Handler>(world: &mut World) {
    if !world.contains_resource::<H>() {
        return;
    }
    let time = H::time(world);
    let mut h = world.resource_mut::<H>();
    h.list_mut().apply_removes();
    h.list_mut().apply_adds(time);
    H::normalize(world, time);
    do_tick::<H>(world, time);
    remove_expired::<H>(world);
    let mut h = world.resource_mut::<H>();
    h.list_mut().apply_removes();
    h.list_mut().apply_adds(time);
}

#[crate::probe::hit]
/// port: InvokeHandlerBase.DoTick — adds and removes are queued meanwhile, so the list holds.
fn do_tick<H: Handler>(world: &mut World, time: f32) {
    if H::CENSUS && world.contains_resource::<crate::npc::poses::TickPoses>() {
        let h = world.resource::<H>().list();
        let due: Vec<Entity> = h.keys.iter().zip(&h.dues).filter(|(a, d)| a.key.method == crate::npc::poses::NPT && time >= **d).filter_map(|(a, _)| a.key.sender.entity()).collect();
        crate::npc::poses::record_due(world, &due);
    }
    let order = visit_order::<H>(world);
    if crate::determinism::invoke_dump::wants(world) {
        let rows: Vec<_> = world.resource::<H>().list().listed_all().collect();
        let name = std::any::type_name::<H>().rsplit("::").next().unwrap_or("?");
        crate::determinism::invoke_dump::frame(world, name, time, &rows, &order);
    }
    for i in order {
        let h = world.resource::<H>().list();
        let (a, due) = (h.keys[i], h.dues[i]);
        // NaN due (a NaN initial or a 0 repeat) runs every frame
        if time < due {
            continue;
        }
        if !a.key.sender.alive(world) || world.resource::<H>().list().del.contains(a.key) {
            world.resource_mut::<H>().list_mut().queue_remove(a);
            continue;
        }
        if a.repeat >= 0.0 {
            let mut next = reschedule(time, due, a.repeat);
            if a.random > 0.0 {
                next += match crate::rand::jitter::pinned(world, a.key.method, a.id, a.random) {
                    Some(v) => v,
                    None => {
                        let key = census_key(world, a.key.method, a.key.sender, a.id);
                        crate::rand::keyed_range(world, DO_TICK, &key, -a.random, a.random)
                    }
                };
                tracing::trace!(target: "rsf_server::invoke", "invoke jitter {} {} t {time} due {due} next {next}", a.key.method, a.id);
            }
            world.resource_mut::<H>().list_mut().dues[i] = next;
        } else {
            world.resource_mut::<H>().list_mut().queue_remove(a);
        }
        // TODO(exact): vanilla runs the action on the destroyed object too (a FireBall's Think: `weapons::fireball_damage`)
        if !a.key.sender.exists(world) {
            continue;
        }
        if !super::invoke_actions::run(world, a) && world.resource_mut::<H>().list_mut().unhandled.insert(a.key.method) && super::invoke_actions::CADENCE_ONLY.iter().all(|(m, _)| *m != a.key.method) {
            tracing::warn!(target: "rsf_server::invoke", "invoke {} of entity {} has no action", a.key.method, a.id);
        }
    }
}

/// The list in order; with a census [`InvokeOrder`], the slots of the invokes vanilla ran this
/// frame take them in vanilla's list order (ours' list lacks vanilla's other invokes, so its
/// swap-removes differ).
fn visit_order<H: Handler>(world: &World) -> Vec<usize> {
    let h = world.resource::<H>().list();
    let mut order: Vec<usize> = (0..h.len()).collect();
    if !H::CENSUS {
        return order;
    }
    let (Some(o), Some(s)) = (world.get_resource::<InvokeOrder>(), world.get_resource::<crate::rand::shared::Shared>()) else { return order };
    let f = world.resource::<crate::sim::SimTime>().frame as i64 - s.start as i64;
    let Some(pos) = o.0.get(&f) else { return order };
    let at = |i: usize| pos.get(&census_key(world, h.keys[i].key.method, h.keys[i].key.sender, h.keys[i].id)).copied();
    let slots: Vec<usize> = order.iter().copied().filter(|&i| at(i).is_some()).collect();
    let mut known = slots.clone();
    known.sort_by_key(|&i| at(i));
    for (slot, i) in slots.into_iter().zip(known) {
        order[slot] = i;
    }
    order
}

/// DoTick's next due before the jitter: `time + repeat - (time - due) % repeat`. Gotcha: vanilla's
/// Mono evaluates that sum in double and rounds once (checked against det-invokes dues).
pub fn reschedule(time: f32, due: f32, repeat: f32) -> f32 {
    let late = time - due;
    (f64::from(time) + f64::from(repeat) - f64::from(late % repeat)) as f32
}

#[crate::probe::hit]
/// port: InvokeHandlerBase.RemoveExpired — 50 senders a frame checked for death.
fn remove_expired<H: Handler>(world: &mut World) {
    let h = world.resource::<H>().list();
    let count = h.len();
    let mut at = if h.null_index >= count { 0 } else { h.null_index };
    let end = (at + 50).min(count);
    let mut dead = Vec::new();
    while at < end {
        let a = world.resource::<H>().list().keys[at];
        if !a.key.sender.alive(world) {
            dead.push(a);
        }
        at += 1;
    }
    let mut h = world.resource_mut::<H>();
    h.list_mut().null_index = at;
    for a in dead {
        h.list_mut().queue_remove(a);
    }
}
