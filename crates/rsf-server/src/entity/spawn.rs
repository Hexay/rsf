//! `GameManager.CreateEntity` + `BaseEntity.Spawn` for prefab entities the server creates at
//! runtime (spawn populations, tree markers, ore hotspots): a fresh net id, the network group of
//! its position and `networkRange`, the network form a new entity of its type saves, colliders.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{BaseCombat, BaseEntity, BaseResource, Entity as ProtoEntity};

use super::saved::Restored;
use super::visibility::NetworkRange;
use super::{NetIds, NetIndex, Networkable, Transform};
use crate::math::Vec3;
use crate::sim::SimTime;
use crate::spawn_group::junk;
use crate::truth::{PrefabInfo, Prefabs};

/// The prefab an entity was created from, where its `Networkable::prefab_id` (wire, save,
/// PrefabAttribute lookups) is another prefab's id ([`Prefabs::runtime_id`]): the hierarchy it
/// has (child templates, a car's presets and sockets) is this one's. Read via [`template_id`].
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct PrefabTemplate(pub u32);

/// The prefab whose hierarchy `e` has: [`PrefabTemplate`], else its `prefab_id`.
pub fn template_id(world: &World, e: Entity) -> Option<u32> {
    world.get::<PrefabTemplate>(e).map(|t| t.0).or_else(|| world.get::<Networkable>(e).map(|n| n.prefab_id))
}

/// `Spawnable`: the entity counts toward a spawn population (`FilenameStringId`), at the
/// position it spawned at (the distribution's cell).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Spawnable {
    pub population: u32,
    pub prefab: u32,
    pub position: Vec3,
}

/// Spawnables killed since the spawner last looked (`Spawnable.OnDisable` → `RemoveInstance`).
#[derive(Resource, Debug, Default)]
pub struct Despawned(pub Vec<Spawnable>);

/// `BaseNetworkable.networkRange`; Medium (the field initializer) when the dump lacks it.
pub fn network_range(info: &PrefabInfo) -> NetworkRange {
    match info.network_range.as_deref() {
        Some("Small") => NetworkRange::Small,
        Some("Large") => NetworkRange::Large,
        _ => NetworkRange::Medium,
    }
}

/// The save chain of a freshly spawned entity of this type: `baseEntity` with the prefab's flags, `baseCombat`
/// {Alive, `StartHealth()`} for combat entities, `resource` {startHealth, stage 0} for staged
/// resources (StagedResourceEntity.Save), `decayEntity` {buildingID 0} for decay entities
/// (DecayEntity.Save).
pub fn network_template(world: &World, prefab: u32, info: &PrefabInfo) -> ProtoEntity {
    let mut e = ProtoEntity {
        base_entity: Some(Box::new(BaseEntity { flags: info.flags, ..Default::default() })),
        ..Default::default()
    };
    if info.is("BaseCombatEntity") {
        e.base_combat = Some(Box::new(BaseCombat {
            state: 0,
            health: crate::combat::hurt::start_health(world, prefab, info),
            ..Default::default()
        }));
    }
    if info.is("StagedResourceEntity") {
        e.resource = Some(Box::new(BaseResource {
            health: info.start_health.unwrap_or_default(),
            stage: 0,
        }));
    }
    if info.is("DecayEntity") {
        e.decay_entity = Some(Box::default());
    }
    e
}

/// port: GameManager.CreateEntity — `rotation` is Euler degrees; ends
/// with `SendNetworkUpdateImmediate` (BaseNetworkable.cs:562), before the group's queued update,
/// so an entity killed in the same frame still reached its viewers. `None` for a prefab the
/// truth dump does not know.
/// port: BaseNetworkable.Spawn
#[crate::probe::hit]
pub fn spawn_prefab(
    world: &mut World,
    prefab: u32,
    position: Vec3,
    rotation: Vec3,
    scale: Vec3,
) -> Option<Entity> {
    spawn_prefab_as(world, None, prefab, position, rotation, scale)
}

/// `spawn_prefab` with a net id taken beforehand (`NetIds::register`), or a fresh one.
pub fn spawn_prefab_as(
    world: &mut World,
    id: Option<super::NetId>,
    prefab: u32,
    position: Vec3,
    rotation: Vec3,
    scale: Vec3,
) -> Option<Entity> {
    let e = create_prefab_as(world, id, prefab, position, rotation, scale)?;
    // TODO(exact): Spawn runs all of ServerInit before this send; these callers (gather spots, markers, throws) run none (fill::place, finish_entity: ServerInit, then send)
    crate::npc::networking::server_init(world, e);
    super::network::send_network_update_immediate(world, e);
    Some(e)
}

/// [`spawn_prefab`] up to, not including, its `SendNetworkUpdateImmediate`: the caller adds
/// its type's state (`ServerInit`) first.
pub fn create_prefab(
    world: &mut World,
    prefab: u32,
    position: Vec3,
    rotation: Vec3,
    scale: Vec3,
) -> Option<Entity> {
    create_prefab_as(world, None, prefab, position, rotation, scale)
}

/// [`spawn_prefab`] for any prefab type: `ServerInit` (the
/// type's state, NPC spawn-group init), the first network update, then its children.
pub fn create_entity(world: &mut World, prefab: u32, position: Vec3, rotation: Vec3) -> Option<Entity> {
    create_entity_with(world, prefab, position, rotation, ())
}

/// [`create_entity`] with a quaternion (`CreateEntity(path, pos, rot)`): the transform keeps it
/// as stored (`StoredRotation`, in the spawn bundle: colliders and navmesh builds pose by it),
/// its children placed under that.
pub fn create_entity_rotated(world: &mut World, prefab: u32, position: Vec3, rotation: rsf_physics::Quat) -> Option<Entity> {
    let stored = super::bounds::StoredRotation::new(rotation);
    create_entity_with(world, prefab, position, stored.euler, stored)
}

fn create_entity_with(world: &mut World, prefab: u32, position: Vec3, rotation: Vec3, extra: impl Bundle) -> Option<Entity> {
    create_entity_scaled(world, prefab, position, rotation, Vec3::new(1.0, 1.0, 1.0), extra)
}

/// [`create_entity`] with a scale and `extra` in the spawn bundle.
pub fn create_entity_scaled(world: &mut World, prefab: u32, position: Vec3, rotation: Vec3, scale: Vec3, extra: impl Bundle) -> Option<Entity> {
    let e = create_prefab_with(world, None, prefab, position, rotation, scale, extra)?;
    finish_entity(world, e);
    Some(e)
}

/// [`create_entity_scaled`] after `CreateEntity`: `Spawn` (`ServerInit`, the first network update,
/// children), for a caller that sets fields in between.
pub fn finish_entity(world: &mut World, e: Entity) {
    let pile = junk::awake_unplaced(world, e);
    crate::npc::entity_zones::init_shared(world, e);
    crate::building::unplanned::before_server_init(world, e);
    init_entity(world, e);
    if let Some(p) = &pile {
        junk::server_init(world, e, p);
    }
    crate::children::spawn_with_first_update(world, e, |w| {
        super::network::send_network_update_immediate(w, e);
        crate::lifecycle::spawned(w, e);
    });
    crate::vehicle::spawned::after_base_spawn(world, e, true);
    match pile {
        Some(_) => junk::spawned(world, e),
        None => crate::spawn_group::junk_misplaced::kill_misplaced(world, e),
    }
}

/// `BaseNetworkable.Spawn`'s InitShared, ServerInit and PostInitShared of a created entity or of one nested in a prefab.
/// TODO(exact): a nested one's `entity_zones::init_shared` and `building::unplanned::before_server_init` aren't run
pub fn init_entity(world: &mut World, e: Entity) {
    crate::spawn_group::npc_init_shared(world, e);
    crate::spawn_group::position_tick_spawned(world, e);
    crate::lifecycle::server_init(world, e);
    crate::spawn_group::npc_server_init(world, e);
}

/// [`create_prefab`] with a net id taken beforehand (`NetIds::register`), or a fresh one.
pub fn create_prefab_as(
    world: &mut World,
    id: Option<super::NetId>,
    prefab: u32,
    position: Vec3,
    rotation: Vec3,
    scale: Vec3,
) -> Option<Entity> {
    create_prefab_with(world, id, prefab, position, rotation, scale, ())
}

/// [`create_prefab_as`] with `extra` in the spawn bundle (seen by `Networkable`'s insert hooks).
pub fn create_prefab_with(
    world: &mut World,
    id: Option<super::NetId>,
    prefab: u32,
    position: Vec3,
    rotation: Vec3,
    scale: Vec3,
    extra: impl Bundle,
) -> Option<Entity> {
    let info = world.resource::<Prefabs>().get(prefab)?.clone();
    let runtime = world.resource::<Prefabs>().runtime_id(prefab);
    let npc = info.is("NPCPlayer");
    if npc {
        crate::npc::pins::yield_to_own(world, id, runtime);
    }
    let id = match id {
        // port: Network.Server.CreateNetworkable(uid)'s RegisterUID
        Some(id) => {
            world.resource_mut::<NetIds>().register(id);
            id
        }
        None => world.resource_mut::<NetIds>().take(),
    };
    let net = Networkable {
        id,
        prefab_id: runtime,
        group: None,
        creation_frame: world.resource::<SimTime>().frame,
    };
    let tf = Transform { position, rotation };
    let template = Restored(network_template(world, prefab, &info));
    let e = world.spawn((net, tf, template, extra)).id();
    if scale != Vec3::new(1.0, 1.0, 1.0) {
        world.entity_mut(e).insert(super::bounds::EntityScale(scale.into()));
    }
    if runtime != prefab {
        world.entity_mut(e).insert(PrefabTemplate(prefab));
    }
    world.resource_mut::<NetIndex>().0.insert(id, e);
    if npc {
        crate::npc::pins::own_spawned(world, e);
    }
    super::regroup::update_world_entity_group(world, e);
    super::colliders::add_colliders(world, e);
    crate::npc::entity_zones::on_enable(world, e);
    crate::npc::navbuild::runtime::on_enable(world, e);
    crate::animal::brain::boot_pose::on_enable(world, e);
    crate::world::destroy_outside_monument_port::enable_spawned(world, e, prefab);
    crate::io::no_players_reset::on_enable(world, e, prefab);
    Some(e)
}

/// port: GameManager.CreateEntity(string,Vector3,Quaternion,bool) — then `Spawn`, of a type whose `ServerInit` sets `limitNetworking` before the
/// first `UpdateNetworkGroup` (`OvergrazedArea`): it joins Limbo and is sent to no one.
#[crate::probe::hit]
pub fn create_limited(world: &mut World, prefab: u32, position: Vec3) -> Option<Entity> {
    let info = world.resource::<Prefabs>().get(prefab)?.clone();
    let id = world.resource_mut::<NetIds>().take();
    let net = Networkable {
        id,
        prefab_id: prefab,
        group: Some(super::visibility::LIMBO_GROUP),
        creation_frame: world.resource::<SimTime>().frame,
    };
    let tf = Transform { position, rotation: Vec3::ZERO };
    let template = Restored(network_template(world, prefab, &info));
    let e = world.spawn((net, tf, template, super::saved::LimitNetworking)).id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    world.resource_mut::<super::groups::Groups>().join(super::visibility::LIMBO_GROUP, id);
    Some(e)
}
