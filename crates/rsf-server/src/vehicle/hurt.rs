//! `TriggerHurtNotChild` on vehicles and siege weapons: the players inside a trigger's box take
//! `DamagePerSecond / DamageTickRate` (× a ground vehicle's speed where the trigger asks) every
//! tick, with the Flesh impact on them. Boxes come from components.json (tools/truth
//! `VehicleDump`).

use bevy_ecs::prelude::*;

use super::hurt_contents::Contents;
use super::hurt_volume::{collider_on, hosts, hurt_prefab, occupants, speed_gated, triggers};
use super::track::Track;
use crate::combat::effects::impact_effect;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::rotation_of;
use crate::entity::{Networkable, Transform};
use crate::sim::SimTime;
use crate::truth::StringPool;
use crate::truth::vehicle_parts::HurtTrigger;

/// Per trigger of the entity: the occupants' entry times and the repeating `OnTick`'s next run;
/// then its HurtEx / Movement records' ([`super::hurt_ex`]).
#[derive(Component, Debug, Default)]
pub struct HurtState(pub(super) Vec<TriggerState>, pub(super) Vec<super::hurt_ex::Slot>);

#[derive(Debug, Default, Clone)]
pub(super) struct TriggerState {
    entered: Contents,
    /// Inside but refused by a plugin's OnEntityEnter.
    refused: Vec<Entity>,
    next_tick: Option<f32>,
    /// When the trigger last went active (`OnEnable`: `timeSinceAcivation`), at a physics step;
    /// active at the first step ours saw = long active.
    active_since: Option<f32>,
    stepped: bool,
}

/// Puts a live host's taken state back: in place when it still has one, as a replace would.
fn put_state(world: &mut World, host: Entity, state: Vec<TriggerState>) {
    if let Some(mut s) = world.get_mut::<HurtState>(host) {
        s.0 = state;
    } else if world.get_entity(host).is_ok() {
        world.entity_mut(host).insert(HurtState(state, Vec::new()));
    }
}

/// When the physics scene steps next (`FixedUpdate`, on the recording's grid when pinned), and
/// whether this frame's `physics_step_due` stepped. `ticking`: the occupants of the trigger whose
/// `OnTick` runs (its host's `HurtState` is taken meanwhile).
#[derive(Resource, Debug, Default)]
struct PhysicsStep {
    next: Option<f32>,
    /// The fixed time (sim) of the step this frame ran.
    at: f32,
    stepped: bool,
    ticking: Vec<Entity>,
}

/// Whether a physics step falls in this frame; once per frame, here. Gotcha: trigger enter/leave
/// callbacks run in the physics step (16 Hz); evaluated per frame, ours ran ~60 ms ahead of
/// vanilla's ticks (batch-3).
fn physics_step_due(world: &mut World) -> bool {
    let now = world.resource::<SimTime>().seconds();
    let due = world.get_resource::<PhysicsStep>().and_then(|s| s.next);
    if let Some(mut s) = world.get_resource_mut::<PhysicsStep>()
        && due.is_some_and(|n| n > now)
    {
        s.stepped = false;
        return false;
    }
    let next = crate::weapons::body_pins::next_fixed_step(world);
    world.insert_resource(PhysicsStep { next: Some(next), at: due.unwrap_or(now), stepped: true, ticking: Vec::new() });
    true
}

/// The pins' clock at this frame's physics step: its fixed time, not the frame's. Vanilla stamps
/// a step's trigger callbacks at the step; a frame whose `Time.time` catches up after a hitch runs
/// a fixed step due up to a frame earlier (hurt2-helikill-s1: 40 ms). Else the frame's clock.
pub(crate) fn step_clock(world: &World) -> Option<f64> {
    let clock = crate::populate::pinned::clock(world)?;
    let Some(s) = world.get_resource::<PhysicsStep>().filter(|s| s.stepped) else { return Some(clock) };
    Some(clock - f64::from(world.resource::<SimTime>().seconds() - s.at))
}

/// Whether this frame's `hurt::frame` stepped physics, for later trigger work in the frame.
/// Gotcha: a second `physics_step_due` call is wrong: frames can repeat a `SimTime`.
pub(crate) fn physics_stepped(world: &World) -> bool {
    world.get_resource::<PhysicsStep>().is_some_and(|s| s.stepped)
}

/// port: TriggerBase.OnEntityEnter (each physics step) + OnObjects/OnEmpty. The `OnTick`
/// invokes they start run later in the frame ([`ticks`]). Runs before the frame's messages: a car
/// spawned in a step's frame is entered at the next step (phase-terrainslice-s1).
/// port: TriggerBase.OnEntityLeave
#[crate::probe::hit]
pub fn frame(world: &mut World) {
    let now = crate::determinism::start::time(world);
    if !physics_step_due(world) {
        return;
    }
    let pinned_now = step_clock(world);
    let reentered = pinned_now.map_or(Vec::new(), |c| super::hurt_pins::npc_enters(world, c));
    let npc_may_enter = pinned_now.is_none_or(|c| super::hurt_pins::npc_may_enter(world, c));
    for (_, host) in hosts(world) {
        let mut state = world.get_mut::<HurtState>(host).map(|mut s| std::mem::take(&mut s.0)).unwrap_or_default();
        let list = triggers(world, host);
        for suffix in ["FrontTrigger", "RearTrigger"] {
            if let Some((_, on)) = list.iter().find(|(t, _)| t.path.ends_with(suffix) && speed_gated(world, host, t)) {
                super::car_body_detach::hurt_trigger(world, host, suffix == "FrontTrigger", *on);
            }
        }
        state.resize(list.len(), TriggerState::default());
        for ((t, on), st) in list.iter().zip(state.iter_mut()) {
            let first = if st.stepped { now } else { f32::NEG_INFINITY };
            st.active_since = if *on { Some(st.active_since.unwrap_or(first)) } else { None };
            st.stepped = true;
            // `SetActive` toggles in FixedUpdate, before the step's overlap: it applies at once
            // (an off trigger empties). Enters land in the step itself (deaths4-sleeperwound-s23:
            // vanilla's ram repel enters at fixed step 734.0, a step lag put ours at 734.0625).
            let now_inside = if *on { occupants(world, host, t) } else { Vec::new() };
            let was: Vec<Entity> = st.entered.iter().map(|(p, _)| p).collect();
            let gate = pinned_now.filter(|_| speed_gated(world, host, t));
            let may_enter = |p: Entity| match (gate, world.get::<crate::entity::player::Player>(p)) {
                (None, _) => true,
                (Some(c), Some(pl)) => super::hurt_pins::player_may_enter(world, c, pl.userid),
                (Some(_), None) => npc_may_enter,
            };
            let overlap: Vec<Entity> = if *on {
                now_inside.into_iter().filter(|&p| collider_on(world, p) && (was.contains(&p) || may_enter(p))).collect()
            } else {
                Vec::new()
            };
            let inside = crate::plugins::trigger_hooks::admit(world, crate::plugins::trigger_hooks::TriggerKind::HurtNotChild, host, &was, &mut st.refused, overlap);
            let left: Vec<Entity> = st
                .entered
                .iter()
                .filter(|&(p, at)| at < now && world.get::<Networkable>(p).is_some_and(|n| reentered.contains(&n.id.0)))
                .map(|(p, _)| p)
                .collect();
            st.entered.retain(|p| inside.contains(&p) && !left.contains(&p));
            if st.entered.is_empty() {
                // OnEmpty's CancelInvoke(OnTick) before the step's enters: a same-step swap restarts
                // the ticks (drops-backpack-s21: a cow out, 22729 in, ticked at once at 423.540).
                st.next_tick = None;
            }
            for p in &inside {
                st.entered.enter(*p, now);
            }
        }
        put_state(world, host, state);
    }
}

/// port: BaseEntity.ForceUpdateTriggers (`MovePosition`'s) for the hurt triggers: the active ones
/// the player left drop it, newly overlapped ones take it at once (a teleport onto a heli whose kill
/// triggers are on dies in that frame's `OnTick`).
#[crate::probe::hit]
pub fn force_update(world: &mut World, player: Entity, enter: bool, exit: bool) {
    if !collider_on(world, player) {
        return;
    }
    let now = crate::determinism::start::time(world);
    for (_, host) in hosts(world) {
        let mut state = world.get_mut::<HurtState>(host).map(|mut s| std::mem::take(&mut s.0)).unwrap_or_default();
        let list = triggers(world, host);
        state.resize(list.len(), TriggerState::default());
        for ((t, on), st) in list.iter().zip(state.iter_mut()) {
            let inside = *on && occupants(world, host, t).contains(&player);
            let was = st.entered.contains(player);
            if was && !inside && exit {
                st.entered.retain(|p| p != player);
            } else if enter && inside && !was && !st.refused.contains(&player) {
                let contents: Vec<Entity> = st.entered.iter().map(|(p, _)| p).collect();
                let mut refused = Vec::new();
                let kind = crate::plugins::trigger_hooks::TriggerKind::HurtNotChild;
                if crate::plugins::trigger_hooks::admit(world, kind, host, &contents, &mut refused, vec![player]).contains(&player) {
                    st.entered.enter(player, now);
                } else {
                    st.refused.push(player);
                }
            }
        }
        put_state(world, host, state);
    }
}

/// port: BasePlayer.RemovePlayerRigidbody's `RemoveFromTriggers` (StartSleeping): the player
/// leaves every hurt trigger at once and its PhysX pair goes with the rigidbody (hunt-15 s23: a
/// sleeper is not hurt; waking re-enters, restarting `DamageDelay`).
#[crate::probe::hit]
pub fn remove_from_triggers(world: &mut World, player: Entity) {
    super::hurt_ex::remove_from_triggers(world, player);
    crate::world::monument_ladders::remove_from_triggers(world, player);
    let Some(mut q) = world.try_query::<&mut HurtState>() else { return };
    for mut s in q.iter_mut(world) {
        for st in s.0.iter_mut() {
            st.entered.retain(|p| p != player);
            st.refused.retain(|&p| p != player);
        }
    }
}

/// port: TriggerHurtNotChild.OnTick (`InvokeRepeating(OnTick, 0, 1 / DamageTickRate)` while
/// occupied). Gotcha: invokes run after the physics step's every enter, so a player that
/// step's `TriggerParent` parented on the host is spared (`parent::trigger::frame` runs first).
/// A replay step between vanilla's frames holds the ticks for the next (`grid::between_frames`).
#[crate::probe::hit]
pub fn ticks(world: &mut World) {
    if crate::clocks::grid::between_frames(world) {
        return;
    }
    let now = crate::determinism::start::time(world);
    for (_, host) in hosts(world) {
        let Some(mut state) = world.get_mut::<HurtState>(host).map(|mut s| std::mem::take(&mut s.0)) else { continue };
        let count = hurt_prefab(world, host).map_or(0, |p| p.components.hurt_triggers.len());
        // Cloned at the first due tick, before any tick can change the world.
        let mut list: Option<Vec<HurtTrigger>> = None;
        for (i, st) in state.iter_mut().take(count).enumerate() {
            st.entered.retain(|p| collider_on(world, p));
            if st.entered.is_empty() {
                st.next_tick = None;
                continue;
            }
            let next = *st.next_tick.get_or_insert(now);
            if next <= now {
                let t = &list.get_or_insert_with(|| hurt_prefab(world, host).map_or(Vec::new(), |p| p.components.hurt_triggers.clone()))[i];
                st.next_tick = Some(crate::entity::invoke_handler::reschedule(now, next, 1.0 / t.tick_rate));
                if st.active_since.is_some_and(|a| now - a < t.activation_delay) {
                    continue;
                }
                // OnTick copies `entityContents` in the set's order.
                let who: Vec<(Entity, f32)> = st.entered.iter().filter(|(p, _)| world.get_entity(*p).is_ok()).collect();
                world.resource_mut::<PhysicsStep>().ticking = who.iter().map(|w| w.0).collect();
                for (p, at) in who {
                    tick(world, host, t, p, at, now);
                }
                world.resource_mut::<PhysicsStep>().ticking.clear();
            }
        }
        put_state(world, host, state);
    }
}

/// Whether the player's `triggers` hold an `IHurtTrigger` (`BasePlayer.EligibleForWounding`).
pub fn in_hurt_trigger(world: &World, player: Entity) -> bool {
    if world.get_resource::<PhysicsStep>().is_some_and(|t| t.ticking.contains(&player)) {
        return true;
    }
    let Some(mut q) = world.try_query::<&HurtState>() else { return false };
    q.iter(world).any(|s| s.0.iter().any(|st| st.entered.contains(player)) || s.1.iter().any(|x| x.hurts(player)))
}

/// port: TriggerHurtNotChild.IsInterested + the OnTick body for one occupant.
#[crate::probe::hit]
fn tick(world: &mut World, host: Entity, t: &HurtTrigger, player: Entity, entered: f32, now: f32) {
    let mounted_here = world
        .get::<super::Mounted>(player)
        .is_some_and(|m| super::vehicle_of(world, m.seat) == Some(host) || m.root == host);
    let mounted_any = world.get::<super::Mounted>(player).is_some();
    if (t.has_source && (mounted_here || crate::children::has_entity_in_parents(world, player, host))) || (t.ignore_all_vehicle_mounted && mounted_any) {
        return;
    }
    if t.damage_delay > 0.0 && entered + t.damage_delay > now {
        return;
    }
    // A player stands upright: its up is world up.
    let y = rsf_physics::v3(0.0, 1.0, 0.0);
    let up = rotation_of(world, host).mul_native(t.rotation).rotate(y);
    let player_type = world.get::<crate::entity::player::Player>(player).is_some();
    let own_up = if player_type { y } else { rotation_of(world, player).rotate(y) };
    if t.require_up_axis && up.dot(own_up) < 0.0 {
        return;
    }
    let mut amount = t.damage_per_second / t.tick_rate;
    // `IHurtTriggerUser` (the multiplier, the driver as initiator): ground vehicles and horses
    // (hunt-12 s30: a standing horse's front trigger hurt for 0).
    let user = t.has_source && super::prefab(world, host).is_some_and(|p| p.is("GroundVehicle") || p.is("RidableHorse"));
    if t.use_source_multiplier && user {
        amount *= speed(world, host).abs();
    }
    if super::hurt_volume::is_npc(world, player) {
        amount *= t.npc_multiplier;
    }
    let Some(pos) = world.get::<Transform>(player).map(|tf| rsf_physics::Vec3::from(tf.position)) else { return };
    let at = pos + y;
    // `item is BasePlayer || item is BaseNpc`: a Gen2 animal (`BaseNPC2`) hits no material.
    let flesh_hit = player_type || crate::npc::is(world, player) || super::prefab(world, player).is_some_and(|p| p.is("BaseNpc"));
    let flesh = if flesh_hit { world.resource::<StringPool>().get("Flesh") } else { 0 };
    let initiator = if user { super::base_vehicle::player_damage_initiator(world, host) } else { None };
    tracing::debug!(
        "hurt trigger {} of {:?} on player {:?}: {amount}",
        t.path,
        world.get::<Networkable>(host).map(|n| n.id.0),
        world.get::<Networkable>(player).map(|n| n.id.0)
    );
    let mut info = HitInfo::new_damage(Some(initiator.unwrap_or(host)), player, t.damage_type, amount, at, rsf_physics::Vec3::ZERO);
    info.hit_position_local = rsf_physics::v3(0.0, 1.0, 0.0);
    info.hit_normal_world = rsf_physics::v3(0.0, 1.0, 0.0);
    info.hit_material = flesh;
    crate::melee::on_attacked(world, player, &mut info);
    if t.hit_impacts && world.get_entity(player).is_ok() {
        impact_effect(world, &info, None);
    }
}

/// port: GroundVehicle.GetSpeed — the pinned body's velocity along its forward.
#[crate::probe::hit]
pub fn speed(world: &World, e: Entity) -> f32 {
    if let Some(v) = super::track_pins::pinned_speed(world, e) {
        return v;
    }
    #[cfg(feature = "physx")]
    if let Some(v) = super::car_px::velocity(world, e) {
        if !super::base_vehicle::is_moving(world, e) {
            return 0.0;
        }
        return v.dot(rotation_of(world, e).rotate(rsf_physics::v3(0.0, 0.0, 1.0)));
    }
    let Some(v) = world.get::<Track>(e).and_then(Track::velocity) else { return 0.0 };
    let fwd = rotation_of(world, e).rotate(rsf_physics::v3(0.0, 0.0, 1.0));
    v.dot(fwd)
}
