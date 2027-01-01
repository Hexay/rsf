//! An animal's corpse (`BaseCorpse` with its `ResourceDispenser`): dropped where it died,
//! gathered like a tree or ore node (`gather::resource::do_gather`, `Flesh`), removed after
//! `server.corpsedespawn` from its last hit. Its rigidbody falls and rests as an `item_physics`
//! body (sphere, PhysX box, or a replay's recorded poses).

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::Corpse;

use crate::combat::corpse::reset_removal_time;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::{self, Outcome};
use crate::entity::bounds::center_point;
use crate::entity::invoke::Invoke;
use crate::entity::saved::Restored;
use crate::entity::{Networkable, Transform};
use crate::gather::dispenser::Dispenser;
use crate::math::Vec3;
use crate::truth::{ItemDefinitions, Prefabs};

/// Marks an animal corpse (its `ResourceDispenser` is a `Dispenser` component).
#[derive(Component, Debug, Clone, Copy)]
pub struct AnimalCorpse;

/// `CorpsePrefab`, `None` when the data says the animal has none.
fn corpse_prefab(world: &World, animal: u32) -> Option<u32> {
    let corpse = world.resource::<Prefabs>().corpses.get(&animal);
    if corpse.is_none() {
        tracing::error!("animal prefab {animal}: no corpse record (truth::corpse_prefabs)");
    }
    *corpse?
}

/// port: State_Dead.StartRagdoll — [`drop_corpse`], then the animal's `KillMessage` 0.5 s later.
/// `false` when its type has no corpse.
#[crate::probe::hit]
pub fn start_ragdoll(world: &mut World, e: Entity) -> bool {
    // its slots roll between nested draws (the corpse's launch, each item): one recorded call
    let dropped = if super::lootable_corpse::drops_lootable(world, e) {
        crate::rand::with_span(world, super::lootable_corpse::SITE, |w| drop_corpse(w, e))
    } else {
        drop_corpse(world, e)
    };
    if dropped {
        crate::entity::invoke_lockstep::invoke(world, e, Invoke::Kill(crate::entity::invoke_lockstep::kill::KILL_MESSAGE), 0.5);
    }
    dropped
}

/// port: SimpleShark.OnDied — the corpse; the caller's base `OnDied` kills at once, so the delayed
/// `KillMessage` never runs.
/// port: FarmableAnimal.OnDied
/// port: RidableHorse.OnDied — the `HorseCorpse`, then off the trough and the tow, its riders down.
/// TODO(exact): its `SaveTraveledDistance`.
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity) {
    if crate::deployable::ctx::is(world, e, "RidableHorse") {
        drop_corpse(world, e);
        crate::vehicle::horse_hitch::try_leave_hitch(world, e);
        #[cfg(feature = "physx")]
        crate::vehicle::horse_tow::tow_detach(world, e);
        crate::vehicle::ragdoll::ragdoll_all_riders(world, e);
        return;
    }
    if crate::deployable::ctx::is(world, e, "FarmableAnimal") {
        crate::deployable::farm::coop_hatch::on_animal_died(world, e);
    }
    let drops = |p: &crate::truth::PrefabInfo| p.is("SimpleShark") || p.is("FarmableAnimal");
    if world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(drops) {
        drop_corpse(world, e);
    }
}

/// `DropCorpse` (BaseEntity.DropCorpse → BaseCorpse.ServerInitCorpse: the animal's centre and
/// rotation, `parentEnt`) and `Spawn`.
/// TODO(exact): `TakeChildren` (what is parented to the animal moves to its corpse).
fn drop_corpse(world: &mut World, e: Entity) -> bool {
    if !crate::combat::convars::CORPSES {
        return false;
    }
    let (Some(net), Some(tf)) = (world.get::<Networkable>(e).cloned(), world.get::<Transform>(e).copied()) else {
        return false;
    };
    let Some(prefab) = corpse_prefab(world, net.prefab_id) else {
        return false;
    };
    let at: Vec3 = center_point(world, e).into();
    let lootable = super::lootable_corpse::is_lootable(world, prefab).then(|| super::lootable_corpse::take_from(world, e, prefab)).flatten();
    let Some(c) = crate::entity::spawn::create_prefab(world, prefab, at, tf.rotation, Vec3::new(1.0, 1.0, 1.0)) else {
        return false;
    };
    if let Some(mut r) = world.get_mut::<Restored>(c) {
        r.0.corpse = Some(Box::new(Corpse { parent_id: NetworkableId(net.id.0) }));
    }
    let loots = lootable.is_some();
    if let Some(state) = lootable {
        world.entity_mut(c).insert(state);
        super::lootable_corpse::setup_horse(world, e, c);
    }
    crate::lifecycle::server_init(world, c);
    if loots {
        super::lootable_corpse::server_init(world, c);
    }
    crate::entity::network::send_network_update_immediate(world, c);
    let launch = crate::item_physics::velocity::corpse_launch(world);
    let shape = body(world, prefab);
    crate::item_physics::settle(world, c, launch, shape, crate::item_physics::net_position::RATE);
    if loots {
        super::lootable_corpse::spawn_loot(world, c, net.prefab_id);
    }
    true
}

/// `SetupRigidBody`'s box (`corpses.json`) as the sphere `item_physics` settles: its middle half
/// extent, centred on the transform, `linearDamping` 0.5 [approximation; a replay pins the
/// recorded poses, `item_physics::track`].
fn body(world: &World, prefab: u32) -> crate::item_physics::Shape {
    let radius = world.get_resource::<crate::combat::data::CombatData>().and_then(|d| d.corpses.get(&prefab)).map_or(0.14, |b| {
        let mut h = [b.half.x, b.half.y, b.half.z];
        h.sort_by(f32::total_cmp);
        h[1]
    });
    crate::item_physics::Shape { radius, offset: 0.0, drag: 0.5 }
}

/// [`body`] of a corpse that is there.
pub fn body_of(world: &World, corpse: Entity) -> crate::item_physics::Shape {
    body(world, world.get::<Networkable>(corpse).map_or(0, |n| n.prefab_id))
}

/// port: BaseCorpse.ServerInit — `ResetRemovalTime`, the `ResourceDispenser`; the rigidbody is
/// `start_ragdoll`'s `settle`. Every non-lootable corpse: a ragdoll's, a console spawn's, a
/// restored one's (`LootableCorpse`s are `combat::corpse`'s).
#[crate::probe::hit]
pub fn server_init(world: &mut World, c: Entity) {
    let Some(p) = world.get::<Networkable>(c).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else { return };
    if !p.is("BaseCorpse") || p.is("LootableCorpse") {
        return;
    }
    let dispenser = p.components.dispenser.clone().and_then(|d| Dispenser::new(&d, world.resource::<ItemDefinitions>()));
    let mut ent = world.entity_mut(c);
    // BaseCorpse.Save always writes `corpse` (`parentID` only with a parent): a console spawn too.
    if let Some(mut r) = ent.get_mut::<Restored>()
        && r.0.corpse.is_none()
    {
        r.0.corpse = Some(Box::default());
    }
    ent.insert(AnimalCorpse);
    if let Some(d) = dispenser {
        ent.insert(d);
    }
    reset_removal_time(world, c);
}

/// port: BaseCorpse.OnAttacked — `ResetRemovalTime`, the dispenser gathers, and a hit that
/// gathered nothing is a plain `BaseCombatEntity.OnAttacked` (its death: `Kill(Gib)`).
/// `blockDamageIfNotGather` is false on every animal and player corpse; no ragdoll push.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, c: Entity, info: &mut HitInfo) {
    reset_removal_time(world, c);
    if world.get::<Dispenser>(c).is_some() {
        crate::gather::resource::do_gather(world, c, info);
    }
    if !info.did_gather && hurt::on_attacked(world, c, info) == Outcome::Died {
        crate::melee::on_died(world, c, info);
    }
}
