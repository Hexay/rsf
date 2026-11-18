//! `TriggerHurtNotChild` on vehicles and siege weapons: the players inside a trigger's box take
//! `DamagePerSecond / DamageTickRate` (× a ground vehicle's speed where the trigger asks) every
//! tick, with the Flesh impact on them. Boxes come from components.json (tools/truth
//! `VehicleDump`).

use bevy_ecs::prelude::*;
use rsf_physics::layers::mask::SERVER_PLAYERS;
use rsf_physics::{Obb, QueryFilter, Volume};

use super::hurt_contents::Contents;
use super::track::Track;
use crate::combat::effects::impact_effect;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::rotation_of;
use crate::entity::net_cached::with_query;
use crate::entity::player::Player;
use crate::entity::{Networkable, Transform};
use crate::physics::Physics;
use crate::sim::SimTime;
use crate::truth::vehicle_parts::HurtTrigger;
use crate::truth::{Prefabs, StringPool};

/// Per trigger of the entity: the occupants' entry times and the repeating `OnTick`'s next run.
#[derive(Component, Debug, Default)]
pub struct HurtState(Vec<TriggerState>);

#[derive(Debug, Default, Clone)]
struct TriggerState {
    entered: Contents,
    /// Inside but refused by a plugin's OnEntityEnter.
    refused: Vec<Entity>,
    next_tick: Option<f32>,
    /// The overlap the previous physics step saw (it takes effect one step later).
    seen: Vec<Entity>,
    /// When the trigger last went active (`OnEnable`: `timeSinceAcivation`), at a physics step;
    /// active at the first step ours saw = long active.
    active_since: Option<f32>,
    stepped: bool,
}

fn hurt_prefab(world: &World, e: Entity) -> Option<&crate::truth::PrefabInfo> {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
}

/// The entity's hurt triggers; a toggled one is kept inactive (empty box) so indices stay stable.
fn triggers(world: &World, e: Entity) -> Vec<(HurtTrigger, bool)> {
    let Some(p) = hurt_prefab(world, e) else {
        return Vec::new();
    };
    // Bike / Snowmobile / ModularCar / TrainCar FixedUpdate: the front trigger only above
    // `hurtTriggerMinSpeed` (1) forwards, the rear one only backwards; other owners never toggle.
    // Their other triggers (a car's PlayerRepelTrigger: hunt-13 s16/s31) stay on, a train's
    // `hurtOrRepelTriggersInternal` aside (approximated: off).
    let toggles = ["Bike", "Snowmobile", "ModularCar", "TrainCar"].iter().any(|c| p.is(c));
    let train = p.is("TrainCar");
    let v = if toggles { speed(world, e) } else { 0.0 };
    // BaseHelicopter.VehicleFixedUpdate: the kill triggers while `linearVelocity.y < 0`, settling
    // jitter included (hunt-10 s27), set before the step that moves the box to the current pose:
    // the velocity carried into the previous one. A fresh body before its first recorded pose is
    // falling (`track::Pending`); unpinned there is no body: off.
    let heli = p.is("BaseHelicopter");
    let falling = heli
        && (super::track::falling(world, e)
            || world.get::<Track>(e).and_then(Track::velocity_before).is_some_and(|v| v.y < 0.0));
    // MagnetCrane.VehicleFixedUpdate: its `OnTriggers` follow the engine.
    let engine_on = crate::base::flags::has(world, e, crate::base::flags::ON);
    let on_only = p.fields.vehicle.as_ref().map_or(&[][..], |v| &v.on_triggers[..]);
    p.components
        .hurt_triggers
        .iter()
        .map(|t| {
            let (front, rear) = (t.path.ends_with("FrontTrigger"), t.path.ends_with("RearTrigger"));
            let on = if heli {
                falling
            } else if t.inactive_self && !toggles {
                false
            } else if front {
                !toggles || v > 1.0
            } else if rear {
                !toggles || v < -1.0
            } else {
                !train
            };
            let name = t.path.rsplit('/').next().unwrap_or(&t.path);
            (t.clone(), on && (engine_on || !on_only.iter().any(|g| g == name)))
        })
        .collect()
}

fn obb(world: &World, e: Entity, t: &HurtTrigger) -> Option<Obb> {
    let pos: rsf_physics::Vec3 = world.get::<Transform>(e)?.position.into();
    let rot = rotation_of(world, e);
    Some(Obb { center: pos + rot.rotate(t.center), rotation: rot.mul_native(t.rotation), half: t.size * 0.5 })
}

/// When the physics scene steps next (`FixedUpdate`, on the recording's grid when pinned), and
/// whether this frame's `physics_step_due` stepped. `ticking`: the occupants of the trigger whose
/// `OnTick` runs (its host's `HurtState` is taken meanwhile).
#[derive(Resource, Debug, Default)]
struct PhysicsStep {
    next: Option<f32>,
    stepped: bool,
    ticking: Vec<Entity>,
}

/// Whether a physics step falls in this frame; once per frame, here. Gotcha: trigger enter/leave
/// callbacks run in the physics step (16 Hz) and see a tick's move a step later; evaluated per
/// frame, ours ran ~60 ms ahead of vanilla's ticks (batch-3), one step late ~30 ms behind.
fn physics_step_due(world: &mut World) -> bool {
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut s) = world.get_resource_mut::<PhysicsStep>()
        && s.next.is_some_and(|n| n > now)
    {
        s.stepped = false;
        return false;
    }
    let next = crate::weapons::body_pins::next_fixed_step(world);
    world.insert_resource(PhysicsStep { next: Some(next), stepped: true, ticking: Vec::new() });
    true
}

/// Whether this frame's `hurt::frame` stepped physics, for later trigger work in the frame.
/// Gotcha: a second `physics_step_due` call is wrong: frames can repeat a `SimTime`.
pub(crate) fn physics_stepped(world: &World) -> bool {
    world.get_resource::<PhysicsStep>().is_some_and(|s| s.stepped)
}

fn hosts(world: &mut World) -> Vec<(u64, Entity)> {
    let mut hosts: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable), With<super::Vehicle>, _>(world, |q, world| {
        let Some(prefabs) = world.get_resource::<Prefabs>() else { return Vec::new() };
        q.iter(world)
            .filter(|(_, n)| prefabs.get(n.prefab_id).is_some_and(|p| !p.components.hurt_triggers.is_empty()))
            .map(|(e, n)| (n.id.0, e))
            .collect()
    });
    hosts.sort_unstable();
    hosts
}

/// port: TriggerBase.OnEntityEnter/Leave (each physics step) + OnObjects/OnEmpty. The `OnTick`
/// invokes they start run later in the frame ([`ticks`]).
#[crate::probe::hit]
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    if !physics_step_due(world) {
        return;
    }
    for (_, host) in hosts(world) {
        let mut state = world.get_mut::<HurtState>(host).map(|mut s| std::mem::take(&mut s.0)).unwrap_or_default();
        let list = triggers(world, host);
        state.resize(list.len(), TriggerState::default());
        for ((t, on), st) in list.iter().zip(state.iter_mut()) {
            let first = if st.stepped { now } else { f32::NEG_INFINITY };
            st.active_since = if *on { Some(st.active_since.unwrap_or(first)) } else { None };
            st.stepped = true;
            // `SetActive` toggles in FixedUpdate, before the step's overlap: it applies at once
            // (an off trigger empties), only the occupants' positions lag a step.
            let now_inside = occupants(world, host, t);
            let seen = std::mem::replace(&mut st.seen, now_inside);
            let overlap: Vec<Entity> = if *on { seen.into_iter().filter(|&p| collider_on(world, p)).collect() } else { Vec::new() };
            let was: Vec<Entity> = st.entered.iter().map(|(p, _)| p).collect();
            let inside = crate::plugins::trigger_hooks::admit(world, crate::plugins::trigger_hooks::TriggerKind::HurtNotChild, host, &was, &mut st.refused, overlap);
            st.entered.retain(|p| inside.contains(&p));
            for p in &inside {
                st.entered.enter(*p, now);
            }
        }
        if world.get_entity(host).is_ok() {
            world.entity_mut(host).insert(HurtState(state));
        }
    }
}

/// port: TriggerHurtNotChild.OnTick (`InvokeRepeating(OnTick, 0, 1 / DamageTickRate)` while
/// occupied). Gotcha: invokes run after the physics step's every enter, so a player that
/// step's `TriggerParent` parented on the host is spared (`parent::trigger::frame` runs first).
#[crate::probe::hit]
pub fn ticks(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    for (_, host) in hosts(world) {
        let Some(mut state) = world.get_mut::<HurtState>(host).map(|mut s| std::mem::take(&mut s.0)) else { continue };
        let list = hurt_prefab(world, host).map_or(Vec::new(), |p| p.components.hurt_triggers.clone());
        for (t, st) in list.iter().zip(state.iter_mut()) {
            st.entered.retain(|p| collider_on(world, p));
            if st.entered.is_empty() {
                st.next_tick = None;
                continue;
            }
            let next = *st.next_tick.get_or_insert(now);
            if next <= now {
                st.next_tick = Some(next + 1.0 / t.tick_rate);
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
        if world.get_entity(host).is_ok() {
            world.entity_mut(host).insert(HurtState(state));
        }
    }
}

/// The players whose server colliders overlap the trigger's box.
fn occupants(world: &mut World, host: Entity, t: &HurtTrigger) -> Vec<Entity> {
    let Some(b) = obb(world, host, t) else { return Vec::new() };
    let phys = world.resource::<Physics>().clone();
    let mut refs = Vec::new();
    phys.world.trigger_overlap(&Volume::Box(b), &QueryFilter::mask(SERVER_PLAYERS), &mut refs);
    let owners: Vec<u64> = refs.into_iter().filter_map(|r| phys.world.describe(r).map(|(_, o)| o)).collect();
    if owners.is_empty() {
        return Vec::new();
    }
    // Same-step enters in net id order: PhysX's pair order is not ported.
    let mut found: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable), With<Player>, _>(world, |q, world| {
        q.iter(world).filter(|(_, n)| owners.contains(&n.id.0)).map(|(e, n)| (n.id.0, e)).collect()
    });
    found.sort_unstable();
    found.into_iter().map(|(_, e)| e).collect()
}

/// `DisablePlayerCollider` (death) runs `RemoveFromTriggers`: a player without colliders leaves at once.
fn collider_on(world: &World, p: Entity) -> bool {
    world.get::<crate::entity::colliders::EntityColliders>(p).is_some()
}

/// Whether the player's `triggers` hold an `IHurtTrigger` (`BasePlayer.EligibleForWounding`).
pub fn in_hurt_trigger(world: &World, player: Entity) -> bool {
    if world.get_resource::<PhysicsStep>().is_some_and(|t| t.ticking.contains(&player)) {
        return true;
    }
    let Some(mut q) = world.try_query::<&HurtState>() else { return false };
    q.iter(world).any(|s| s.0.iter().any(|st| st.entered.contains(player)))
}

/// port: TriggerHurtNotChild.IsInterested + the OnTick body for one occupant.
#[crate::probe::hit]
fn tick(world: &mut World, host: Entity, t: &HurtTrigger, player: Entity, entered: f32, now: f32) {
    let mounted_here = world
        .get::<super::Mounted>(player)
        .is_some_and(|m| super::vehicle_of(world, m.seat) == Some(host) || m.root == host);
    let mounted_any = world.get::<super::Mounted>(player).is_some();
    if (t.has_source && (mounted_here || in_parents(world, player, host))) || (t.ignore_all_vehicle_mounted && mounted_any) {
        return;
    }
    if t.damage_delay > 0.0 && entered + t.damage_delay > now {
        return;
    }
    // A player stands upright: its up is world up.
    let up = rotation_of(world, host).mul_native(t.rotation).rotate(rsf_physics::v3(0.0, 1.0, 0.0));
    if t.require_up_axis && up.y < 0.0 {
        return;
    }
    let mut amount = t.damage_per_second / t.tick_rate;
    // `IHurtTriggerUser` (the multiplier, the driver as initiator): ground vehicles and horses
    // (hunt-12 s30: a standing horse's front trigger hurt for 0).
    let user = t.has_source && super::prefab(world, host).is_some_and(|p| p.is("GroundVehicle") || p.is("RidableHorse"));
    if t.use_source_multiplier && user {
        amount *= speed(world, host).abs();
    }
    let Some(pos) = world.get::<Transform>(player).map(|tf| rsf_physics::Vec3::from(tf.position)) else { return };
    let at = pos + rsf_physics::v3(0.0, 1.0, 0.0);
    let flesh = world.resource::<StringPool>().get("Flesh");
    let driver = if user {
        super::seats_of(world, host)
            .into_iter()
            .filter(|&s| super::is_driver_seat(world, host, s))
            .find_map(|s| super::mount::mounted_on(world, s))
    } else {
        None
    };
    tracing::debug!(
        "hurt trigger {} of {:?} on player {:?}: {amount}",
        t.path,
        world.get::<Networkable>(host).map(|n| n.id.0),
        world.get::<Networkable>(player).map(|n| n.id.0)
    );
    let mut info = HitInfo::new_damage(Some(driver.unwrap_or(host)), player, t.damage_type, amount, at, rsf_physics::Vec3::ZERO);
    info.hit_position_local = rsf_physics::v3(0.0, 1.0, 0.0);
    info.hit_normal_world = rsf_physics::v3(0.0, 1.0, 0.0);
    info.hit_material = flesh;
    crate::combat::player::on_attacked(world, player, &mut info);
    if t.hit_impacts && world.get_entity(player).is_ok() {
        impact_effect(world, &info, None);
    }
}

/// `BasePlayer.HasEntityInParents(host)`: a player parented (`TriggerParent`) on the host or
/// on something under it.
fn in_parents(world: &World, player: Entity, host: Entity) -> bool {
    let mut at = crate::parent::of(world, player).map(|p| p.entity);
    for _ in 0..8 {
        match at {
            Some(x) if x == host => return true,
            Some(x) => at = crate::children::parent_of(world, x),
            None => return false,
        }
    }
    false
}

/// port: GroundVehicle.GetSpeed — the pinned body's velocity along its forward.
#[crate::probe::hit]
pub fn speed(world: &World, e: Entity) -> f32 {
    let Some(v) = world.get::<Track>(e).and_then(Track::velocity) else { return 0.0 };
    let fwd = rotation_of(world, e).rotate(rsf_physics::v3(0.0, 0.0, 1.0));
    v.dot(fwd)
}
