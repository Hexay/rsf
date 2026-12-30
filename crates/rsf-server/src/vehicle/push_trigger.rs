//! `TriggerPlayerForce`: the triggers that push players out from under a boat's hull (a finished boat's and one still on
//! its station) or out of a car, siege weapon or work cart. State lives in [`super::hurt`]'s step clock. A replay sends
//! the recording's pushes instead ([`super::pins`]).

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::hurt_contents::Contents;
use super::push_trigger_volume::{PushTrigger, hosts_due, occupants, triggers, up};
use crate::entity::antihack::AntiHack;
use crate::entity::bounds::{position, world_frame};
use crate::entity::player::Player;
use crate::entity::{Networkable, player_flags, rpc, standing};
use crate::math::unity as u;

/// `InvokeRepeating(HackDisableTick, 0f, 3.75f)` and `HACK_DISABLE_TIME`.
const HACK_DISABLE_REPEAT: f32 = 3.75;
const HACK_DISABLE_TIME: f32 = 4.0;
/// `InvokeRepeatingFixedTime`'s time and repeat.
const FIXED_TIME_REPEAT: f32 = 0.01;

/// One occupied trigger, by its host's net id and its index in the host's [`triggers`].
#[derive(Debug, Clone)]
pub(super) struct Pushing {
    host: Entity,
    contents: Contents,
    next_hack_disable: f32,
    /// When `ProcessContentsFixed` is due, on `Time.fixedTime`; `None` until `ApplyAdds`.
    next_push: Option<f32>,
}

pub(super) type Held = BTreeMap<(u64, usize), Pushing>;

/// port: TriggerPlayerForce.IsInterested — for players.
#[crate::probe::hit]
fn is_interested(world: &World, player: Entity) -> bool {
    if (player_flags::is_admin(world, player) || player_flags::is_developer(world, player)) && standing::is_flying(world, player) {
        return false;
    }
    !crate::combat::state::is_dead(world, player) && !player_flags::is_mounted(world, player)
}

/// port: TriggerPlayerForce.GetPushVelocity
#[crate::probe::hit]
fn get_push_velocity(t: &PushTrigger, at: Vec3) -> Vec3 {
    if t.push_down {
        return t.up * -1.0 * t.push_velocity;
    }
    let mut out = u::normalized_v(at - t.center);
    out.y = 0.2;
    u::normalized_v(out) * t.push_velocity
}

/// port: BasePlayer.ApplyInheritedVelocity
#[crate::probe::hit]
fn apply_inherited_velocity(world: &mut World, player: Entity, velocity: Vec3) {
    let (v, parent) = match crate::parent::of(world, player).map(|p| p.entity) {
        Some(p) => {
            let local = u::transform::inverse_transform_direction(&crate::determinism::place::world_chain(world, p), velocity);
            (local, world.get::<Networkable>(p).map_or(0, |n| n.id.0))
        }
        None => (velocity, 0),
    };
    if super::pins::replaying(world) {
        return super::push_shadow::line(world, "ours", player, v, parent);
    }
    let target = world.get::<Player>(player).and_then(|p| p.owner).zip(world.get::<Networkable>(player).map(|n| n.id));
    if let Some((conn, id)) = target {
        let args = [v.x, v.y, v.z].into_iter().flat_map(f32::to_le_bytes).chain(parent.to_le_bytes()).collect();
        let name = world.resource::<crate::truth::StringPool>().get("SetInheritedVelocity");
        rpc::client_rpc(&mut world.resource_mut::<crate::net::Outbox>(), conn, id, name, args);
    }
    if let Some(mut ah) = world.get_mut::<AntiHack>(player) {
        ah.state.pause_speedhack(1.0);
    }
}

/// port: TriggerPlayerForce.ProcessContentsFixed — for one trigger.
/// TODO(exact): contents that are no player: `ApplyInheritedVelocity` of `NPCPlayer`, `BaseNPC2` and a rigid body.
#[crate::probe::hit]
fn process_contents_fixed(world: &mut World, t: &PushTrigger, contents: &Contents) {
    for (e, _) in contents.iter() {
        let (at, turned) = world_frame(world, e);
        if t.require_up_axis && up(turned).dot(t.up) < 0.0 {
            continue;
        }
        if is_interested(world, e) {
            apply_inherited_velocity(world, e, get_push_velocity(t, at));
        }
    }
}

/// port: TriggerPlayerForce.OnEntityLeave
#[crate::probe::hit]
fn on_entity_leave(world: &mut World, held: &mut Pushing, e: Entity) {
    held.contents.retain(|c| c != e);
    if world.get_entity(e).is_ok() {
        apply_inherited_velocity(world, e, Vec3::ZERO);
    }
}

/// port: TriggerPlayerForce.OnObjects — the first one in starts the pushes ([`late_update`]) and `HackDisableTick` now.
#[crate::probe::hit]
fn on_objects(host: Entity, now: f32) -> Pushing {
    Pushing { host, contents: Contents::default(), next_hack_disable: now, next_push: None }
}

/// Whether the triggers run: a replay takes vanilla's pushes from its recording, ours only log beside them.
fn live(world: &World) -> bool {
    !super::pins::replaying(world) || super::push_shadow::on(world)
}

/// `InvokeHandlerFixedTime.LateUpdate` for these triggers, after the frame's messages: one push a frame however many
/// steps it had, none in a frame without (accept-boats-v3 loses one at every hitch).
/// TODO(exact): several occupied triggers push in net id order, vanilla's in the order their invokes began.
pub fn late_update(world: &mut World) {
    let fixed = super::hurt::stepped_at(world);
    let mut held = super::hurt::take_pushing(world);
    for (&(_, i), p) in &mut held {
        let Some(due) = p.next_push else {
            p.next_push = Some(fixed + FIXED_TIME_REPEAT);
            continue;
        };
        if fixed < due {
            continue;
        }
        p.next_push = Some(crate::entity::invoke_handler::reschedule(fixed, due, FIXED_TIME_REPEAT));
        if let Some(t) = triggers(world, p.host).get(i) {
            process_contents_fixed(world, t, &p.contents);
        }
    }
    super::hurt::put_pushing(world, held);
}

/// Whether `player` joined a push trigger before every parenting one of its parent's: `ForceUpdateTriggers` leaves in
/// the order of `triggers`. TODO(exact): joined in the same step or teleport, the order PhysX reports them in.
pub fn leaves_first(world: &mut World, player: Entity) -> bool {
    let Some(parent) = crate::parent::of(world, player).map(|p| p.entity) else { return false };
    let held = super::hurt::take_pushing(world);
    let pushed = held.values().flat_map(|p| p.contents.iter()).filter(|&(e, _)| e == player).map(|(_, at)| at).reduce(f32::min);
    super::hurt::put_pushing(world, held);
    let contacts = world.get::<Player>(player).map(|p| p.parent_triggers.inside.clone()).unwrap_or_default();
    let last = contacts.iter().filter(|c| c.host == parent && c.left.is_none()).map(|c| c.entered).reduce(f32::max);
    pushed.zip(last).is_some_and(|(push, parenting)| push < parenting)
}

/// One physics step's leaves and enters.
/// TODO(exact): a destroyed host's zero goes out at the next step, vanilla's at once.
pub fn frame(world: &mut World) {
    if !super::hurt::physics_stepped(world) || !live(world) {
        return;
    }
    let now = crate::determinism::start::time(world);
    let mut held = super::hurt::take_pushing(world);
    for (&(_, i), p) in &mut held {
        // `OnDisable`, or the host's end
        let gone = world.get_entity(p.host).is_err() || triggers(world, p.host).len() <= i;
        for e in p.contents.iter().map(|(e, _)| e).filter(|_| gone).collect::<Vec<_>>() {
            on_entity_leave(world, p, e);
        }
    }
    for (id, host) in hosts_due(world, &held.values().map(|p| p.host).collect::<Vec<_>>()) {
        for (i, t) in triggers(world, host).iter().enumerate() {
            let inside = occupants(world, host, t);
            for e in contents_of(&held, (id, i)).into_iter().filter(|e| !inside.contains(e)) {
                if let Some(p) = held.get_mut(&(id, i)) {
                    on_entity_leave(world, p, e);
                }
            }
            held.retain(|_, p| !p.contents.is_empty());
            for e in inside {
                if !contents_of(&held, (id, i)).contains(&e) {
                    super::push_shadow::line(world, "enter", e, Vec3::ZERO, id);
                }
                enter(&mut held, (id, i), host, e, now);
            }
        }
    }
    held.retain(|_, p| !p.contents.is_empty());
    super::hurt::put_pushing(world, held);
}

fn contents_of(held: &Held, key: (u64, usize)) -> Vec<Entity> {
    held.get(&key).map_or(Vec::new(), |p| p.contents.iter().map(|(e, _)| e).collect())
}

fn enter(held: &mut Held, key: (u64, usize), host: Entity, e: Entity, now: f32) {
    let p = held.entry(key).or_insert_with(|| on_objects(host, now));
    if !p.contents.contains(e) {
        p.contents.enter(e, now);
    }
}

/// `BaseEntity.ForceUpdateTriggers` for these triggers: a teleport's leave sends its zero at once.
pub fn force_update(world: &mut World, player: Entity, may_enter: bool, may_exit: bool) {
    if !live(world) || !super::hurt_volume::collider_on(world, player) {
        return;
    }
    let now = crate::determinism::start::time(world);
    let mut held = super::hurt::take_pushing(world);
    let holding: Vec<Entity> = held.values().map(|p| p.host).collect();
    for (id, host) in hosts_due(world, &holding) {
        for (i, t) in triggers(world, host).iter().enumerate() {
            let inside = occupants(world, host, t).contains(&player);
            let was = contents_of(&held, (id, i)).contains(&player);
            if was && !inside && may_exit {
                if let Some(p) = held.get_mut(&(id, i)) {
                    on_entity_leave(world, p, player);
                }
            } else if inside && !was && may_enter {
                super::push_shadow::line(world, "enter", player, Vec3::ZERO, id);
                enter(&mut held, (id, i), host, player, now);
            }
        }
    }
    held.retain(|_, p| !p.contents.is_empty());
    super::hurt::put_pushing(world, held);
}

/// `BaseEntity.RemoveFromTriggers` for these triggers.
pub fn remove_from_triggers(world: &mut World, player: Entity) {
    let mut held = super::hurt::take_pushing(world);
    for p in held.values_mut().filter(|p| p.contents.contains(player)) {
        on_entity_leave(world, p, player);
    }
    held.retain(|_, p| !p.contents.is_empty());
    super::hurt::put_pushing(world, held);
}

/// port: TriggerPlayerForce.HackDisableTick — every occupied trigger's, when due.
#[crate::probe::hit]
pub fn hack_disable_ticks(world: &mut World) {
    if super::pins::replaying(world) {
        return;
    }
    let now = crate::determinism::start::time(world);
    let mut held = super::hurt::take_pushing(world);
    for p in held.values_mut().filter(|p| p.next_hack_disable <= now) {
        p.next_hack_disable = crate::entity::invoke_handler::reschedule(now, p.next_hack_disable, HACK_DISABLE_REPEAT);
        for (e, _) in p.contents.iter().filter(|&(e, _)| is_interested(world, e)).collect::<Vec<_>>() {
            if let Some(mut ah) = world.get_mut::<AntiHack>(e) {
                ah.state.pause_vehicle_noclip(HACK_DISABLE_TIME);
                ah.state.pause_speedhack(HACK_DISABLE_TIME);
            }
        }
    }
    super::hurt::put_pushing(world, held);
}

/// How far `player` is from `host`'s origin.
pub(super) fn distance(world: &World, host: Entity, player: Entity) -> Option<f32> {
    Some((position(world, player)? - position(world, host)?).length())
}
