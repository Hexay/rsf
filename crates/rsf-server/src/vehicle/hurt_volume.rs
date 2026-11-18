//! The hurt triggers of a vehicle or siege weapon: which hosts carry them, which are on this
//! step, their world boxes and the players inside. See [`super::hurt`].

use bevy_ecs::prelude::*;
use rsf_physics::layers::mask::SERVER_PLAYERS;
use rsf_physics::{Obb, QueryFilter, Volume};

use super::hurt::speed;
use super::track::Track;
use crate::entity::bounds::rotation_of;
use crate::entity::net_cached::with_query;
use crate::entity::player::Player;
use crate::entity::{Networkable, Transform};
use crate::physics::Physics;
use crate::truth::Prefabs;
use crate::truth::vehicle_parts::HurtTrigger;

pub(super) fn hurt_prefab(world: &World, e: Entity) -> Option<&crate::truth::PrefabInfo> {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
}

/// The entity's hurt triggers; a toggled one is kept inactive (empty box) so indices stay stable.
pub(super) fn triggers(world: &World, e: Entity) -> Vec<(HurtTrigger, bool)> {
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
    // falling (`track::Pending`); unpinned there is no body: off. An awake body (`Reserved7` off)
    // with no pose for a while but within `UNSEEN_AWAKE` of its last counts as on: its settling
    // jitter's sign is unseen.
    let heli = p.is("BaseHelicopter");
    let track = world.get::<Track>(e);
    let unseen = track.zip(crate::populate::pinned::clock(world)).is_some_and(|(k, t)| k.unobserved(t, UNSEEN_AWAKE));
    let unseen_awake = unseen && !crate::base::flags::has(world, e, crate::base::flags::RESERVED7);
    let falling = heli
        && (super::track::falling(world, e) || unseen_awake || track.and_then(Track::velocity_before).is_some_and(|v| v.y < 0.0));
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

/// How long after its last recorded pose an unseen awake heli's kill triggers stay on. Measured,
/// not derived: social2-poi-s38 brackets it to 0.642 s (on) – 0.658 s (off).
const UNSEEN_AWAKE: f64 = 0.65;

fn obb(world: &World, e: Entity, t: &HurtTrigger) -> Option<Obb> {
    let pos: rsf_physics::Vec3 = world.get::<Transform>(e)?.position.into();
    let rot = rotation_of(world, e);
    Some(Obb { center: pos + rot.rotate(t.center), rotation: rot.mul_native(t.rotation), half: t.size * 0.5 })
}

/// Vehicles whose prefab has hurt triggers, in net id order.
pub(super) fn hosts(world: &mut World) -> Vec<(u64, Entity)> {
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

/// The players whose server colliders overlap the trigger's box.
pub(super) fn occupants(world: &mut World, host: Entity, t: &HurtTrigger) -> Vec<Entity> {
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
pub(super) fn collider_on(world: &World, p: Entity) -> bool {
    world.get::<crate::entity::colliders::EntityColliders>(p).is_some()
}
