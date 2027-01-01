//! The hurt triggers of a vehicle or siege weapon: which hosts carry them, which are on this
//! step, their world boxes and the players and NPCs inside. See [`super::hurt`].

use bevy_ecs::prelude::*;
use rsf_physics::{Obb, QueryFilter, Volume};

use super::hurt_tick::user_speed;
use super::track::Track;
use crate::entity::bounds::rotation_of;
use crate::entity::net_cached::net_cached;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::physics::Physics;
use crate::truth::Prefabs;
use crate::truth::vehicle_parts::HurtTrigger;

pub(super) fn hurt_prefab(world: &World, e: Entity) -> Option<&crate::truth::PrefabInfo> {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
}

const SPEED_TOGGLED: [&str; 4] = ["Bike", "Snowmobile", "ModularCar", "TrainCar"];

/// A front/rear trigger [`triggers`] switches by `GetSpeed`.
pub(super) fn speed_gated(world: &World, host: Entity, t: &HurtTrigger) -> bool {
    (t.path.ends_with("FrontTrigger") || t.path.ends_with("RearTrigger"))
        && hurt_prefab(world, host).is_some_and(|p| SPEED_TOGGLED.iter().any(|c| p.is(c)))
}

/// `TrainCar.hurtOrRepelTriggersInternal`: whether the object at `path`, one of them, is on (both ways, coupled or not).
pub(super) fn train_repels(world: &World, e: Entity, p: &crate::truth::PrefabInfo, path: &str) -> Option<bool> {
    let list = world.resource::<Prefabs>().field_poses.all(p.id, "hurtOrRepelTriggersInternal");
    list.iter().flatten().any(|g| g.path == path).then(|| user_speed(world, e).abs() > 1.0)
}

/// The entity's hurt triggers; a toggled one is kept inactive (empty box) so indices stay stable.
pub(super) fn triggers(world: &World, e: Entity) -> Vec<(HurtTrigger, bool)> {
    let Some(p) = hurt_prefab(world, e) else {
        return Vec::new();
    };
    // Bike / Snowmobile / ModularCar / TrainCar FixedUpdate: the front trigger only above
    // `hurtTriggerMinSpeed` (1) forwards, the rear one only backwards; other owners never toggle.
    // Their other triggers (a car's PlayerRepelTrigger: hunt-13 s16/s31) stay on, a train's [`train_repels`] aside.
    let toggles = SPEED_TOGGLED.iter().any(|c| p.is(c));
    let v = if toggles { user_speed(world, e) } else { 0.0 };
    // BaseHelicopter.VehicleFixedUpdate: the kill triggers while `linearVelocity.y < 0`, settling
    // jitter included (hunt-10 s27), set before the step whose overlap takes the box at the current
    // pose: the velocity carried into it (siege-wire-s4: a fresh heli's first pose turns them on,
    // the next one was a step late for 33063 walking out). A fresh body before its first recorded pose is
    // falling (`track::Pending`); unpinned there is no body: off. With vanilla's enters probed,
    // they decide (`hurt_pins`); without, an awake body (`Reserved7` off) between poses is off.
    let heli = p.is("BaseHelicopter");
    let track = world.get::<Track>(e);
    let pinned = heli.then(|| super::hurt::step_clock(world)).flatten().and_then(|now| super::hurt_pins::due(world, e, now));
    let unseen = heli && track.is_some_and(Track::unobserved) && !crate::base::flags::has(world, e, crate::base::flags::RESERVED7);
    let falling = pinned.unwrap_or_else(|| {
        heli && !unseen && (super::track::falling(world, e) || track.and_then(Track::velocity).is_some_and(|v| v.y < 0.0))
    });
    // MagnetCrane.VehicleFixedUpdate: its `OnTriggers` follow the engine.
    let engine_on = crate::base::flags::has(world, e, crate::base::flags::ON);
    let on_only = p.fields.vehicle.as_ref().map_or(&[][..], |v| &v.on_triggers[..]);
    p.components
        .hurt_triggers
        .iter()
        .map(|t| {
            let (front, rear) = (t.path.ends_with("FrontTrigger"), t.path.ends_with("RearTrigger"));
            let holds = |f: i32| p.is("TrainCar") && crate::base::flags::has(world, e, f);
            let coupled = (front && holds(crate::base::flags::RESERVED2)) || (rear && holds(crate::base::flags::RESERVED3));
            let on = if heli {
                falling
            } else if p.is("HotAirBalloon") {
                world.get::<super::engine::Engine>(e).is_some_and(|en| en.0.balloon.crushing)
            } else if coupled || (t.inactive_self && !toggles) {
                false
            } else if front {
                !toggles || v > 1.0
            } else if rear {
                !toggles || v < -1.0
            } else {
                train_repels(world, e, p, &t.path).unwrap_or(true)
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

/// Vehicles whose prefab has hurt triggers, in net id order.
pub(super) fn hosts(world: &mut World) -> Vec<(u64, Entity)> {
    let candidates = net_cached(world, HostsKey, |world| {
        let mut q = world.query::<(Entity, &Networkable)>();
        let Some(prefabs) = world.get_resource::<Prefabs>() else { return Vec::new() };
        let mut v: Vec<(u64, Entity)> = q
            .iter(world)
            .filter(|(_, n)| prefabs.get(n.prefab_id).is_some_and(|p| !p.components.hurt_triggers.is_empty()))
            .map(|(e, n)| (n.id.0, e))
            .collect();
        v.sort_unstable();
        v
    });
    // a balloon is no BaseVehicle
    let hurts = |e: Entity| world.get::<super::Vehicle>(e).is_some() || world.get::<super::engine::Engine>(e).is_some_and(|en| en.0.kind == rsf_vehicle::Kind::Balloon);
    candidates.iter().copied().filter(|&(_, e)| hurts(e)).collect()
}

/// Own `net_cached` slot (see its gotcha).
#[derive(PartialEq)]
struct HostsKey;

/// The players whose server colliders overlap the trigger's box.
pub(super) fn occupants(world: &mut World, host: Entity, t: &HurtTrigger) -> Vec<Entity> {
    let Some(b) = obb(world, host, t) else { return Vec::new() };
    let phys = world.resource::<Physics>().clone();
    let mut refs = Vec::new();
    phys.world.trigger_overlap(&Volume::Box(b), &QueryFilter::mask(t.interest_layers), &mut refs);
    let mut owners: Vec<u64> = refs.into_iter().filter_map(|r| phys.world.describe(r).map(|(_, o)| o)).collect();
    // Same-step enters in net id order: PhysX's pair order is not ported. Untested: vanilla's
    // TriggerBase.OnEntityEnter probes don't name the trigger, so no corpus pair isolates one.
    owners.sort_unstable();
    owners.dedup();
    let index = &world.resource::<NetIndex>().0;
    let found: Vec<Entity> = owners.iter().filter_map(|o| index.get(&NetId(*o)).copied()).collect();
    found.into_iter().filter(|&e| e != host && interested(world, t, e)).collect()
}

/// port: TriggerHurtNotChild.InterestedInObject — `ignoreNPC` drops an `IsNpc`. Ported for players
/// and NPCs only: other entities on `interestLayers` (loot, resources) are not taken.
#[crate::probe::hit]
fn interested(world: &World, t: &HurtTrigger, e: Entity) -> bool {
    let npc = is_npc(world, e);
    (npc || world.get::<Player>(e).is_some()) && !(t.ignore_npc && npc)
}

/// `BaseEntity.IsNpc`: the overriding types.
pub(super) fn is_npc(world: &World, e: Entity) -> bool {
    const NPCS: [&str; 6] = ["BaseNpc", "BaseNPC2", "NPCPlayer", "RidableHorse", "SimpleShark", "WildlifeHazard"];
    crate::npc::is(world, e) || hurt_prefab(world, e).is_some_and(|p| NPCS.iter().any(|n| p.is(n)))
}

/// `DisablePlayerCollider` (death) runs `RemoveFromTriggers`: a player without colliders leaves at once.
pub(super) fn collider_on(world: &World, p: Entity) -> bool {
    world.get::<crate::entity::colliders::EntityColliders>(p).is_some()
}
