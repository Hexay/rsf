//! CargoShip's sub-entities (escape boat, microphone + speakers, CCTV cameras), its building
//! check, layouts and camera groups, plus the small callees. Ours spawns the sub-entities from the
//! children template (`children::spawn_for`), then wires them ([`link_speakers`]); `spawn_sub_entities`
//! is unwired.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, QueryFilter, Vec3 as PVec3};

use crate::children::parenting::set_parent;
use crate::entity::{NetId, NetIndex, Networkable};

fn is(world: &World, e: Entity, ty: &str) -> bool {
    super::super::is(world, e, ty)
}

fn alive(world: &World, e: Entity) -> bool {
    world.get_entity(e).is_ok() && !crate::entity::networkable_port::is_destroyed(world, e)
}

/// port: PlayerBoat.GetParentPlayerBoat
#[crate::probe::hit]
pub fn get_parent_player_boat(world: &World, entity: Option<Entity>, include_entity_itself: bool) -> Option<Entity> {
    let mut entity = entity?;
    if include_entity_itself && is(world, entity, "PlayerBoat") {
        return Some(entity);
    }
    let mut parent = crate::entity::hierarchy_port::get_parent_entity(world, entity);
    while let Some(p) = parent {
        if is(world, p, "PlayerBoat") {
            return Some(p);
        }
        entity = p;
        parent = crate::entity::hierarchy_port::get_parent_entity(world, entity);
    }
    None
}

/// port: PlayerBoat.IsChildOfFinishedPlayerBoat
#[crate::probe::hit]
pub fn is_child_of_finished_player_boat(world: &World, entity: Entity) -> bool {
    get_parent_player_boat(world, Some(entity), false).is_some()
}

/// port: CargoShip.BuildingCheck — Vis.Entities(WorldSpaceBounds, mask 2162689): junk piles sink,
/// other live decay entities not on the ship (and not `AllowOnCargoShip`, not on a player boat) gib.
#[crate::probe::hit]
pub fn building_check(world: &mut World, e: Entity) {
    let Some(obb) = crate::entity::bounds::world_bounds(world, e) else { return };
    let list: Vec<Entity> = {
        let Some(phys) = world.get_resource::<crate::physics::Physics>() else { return };
        let index = &world.resource::<NetIndex>().0;
        let ids = phys.world.overlap_owners_ordered(&crate::building::geom::obb_volume(&obb), &QueryFilter::mask(2_162_689));
        ids.into_iter().filter_map(|id| index.get(&NetId(id)).copied()).collect()
    };
    for item in list {
        if is(world, item, "JunkPileWater") {
            // TODO(exact): JunkPileWater.SinkAndDestroy is not ported
            continue;
        }
        let decay = world.get::<crate::building::Decay>(item).is_some() || is(world, item, "DecayEntity");
        if !decay || !alive(world, item) {
            continue;
        }
        let on_ship = crate::entity::hierarchy_port::get_parent_entity(world, item) == Some(e);
        let allow = super::super::raw_field(world, item, "AllowOnCargoShip").and_then(|v| v.as_bool()).unwrap_or(false);
        if !on_ship && !crate::combat::state::is_dead(world, item) && !allow && !is_child_of_finished_player_boat(world, item) {
            crate::entity::kill::kill_mode(world, item, rsf_net::DestroyMode::GIB);
        }
    }
}

/// port: RHIB.AddFuel
#[crate::probe::hit]
pub fn rhib_add_fuel(world: &mut World, e: Entity, amount: i32) {
    let _ = crate::vehicle::engine::add_fuel(world, e, amount);
}

/// port: BaseVehicle.SetToKinematic — `savedCollisionDetectionMode`, Discrete, kinematic.
#[crate::probe::hit]
pub fn set_to_kinematic(_world: &mut World, _e: Entity) {
    // TODO(exact): no rigidbody state (isKinematic, collisionDetectionMode) is kept for vehicles here
}

/// The prefab-space points SpawnSubEntities reads, world space (the ship's children's poses).
#[derive(Debug, Clone, Default)]
pub struct SubEntityPoints {
    pub escape_boat: (PVec3, Quat),
    pub microphone: (PVec3, Quat),
    pub speakers: Vec<(PVec3, Quat)>,
    /// `cctvCameras`: camera point, `cameraIdentifier`, look-at point.
    pub cameras: Vec<(PVec3, Quat, String, PVec3)>,
}

fn create(world: &mut World, path: &str, at: (PVec3, Quat), owner: Entity) -> Option<Entity> {
    let id = world.resource::<crate::truth::Prefabs>().id_of(path)?;
    let pos = crate::math::Vec3::new(at.0.x, at.0.y, at.0.z);
    // TODO(exact): CreateEntity + SetParent(worldPositionStays) + Spawn; ours spawns, then parents
    let e = crate::entity::spawn::create_entity_rotated(world, id, pos, at.1)?;
    set_parent(world, e, Some(owner), 0, true, false);
    Some(e)
}

fn prefab(world: &World, e: Entity, field: &str) -> String {
    super::super::raw_field(world, e, field).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

/// port: MicrophoneStand.SpawnChildEntity — the IO sub-entity at `IOSubEntitySpawnPos` (its local
/// pose, fieldposes.json: a direct child of the root), `enableSaving` copied, parented, spawned;
/// `ioEntity` set; SendNetworkUpdate.
#[crate::probe::hit]
pub fn microphone_spawn_child_entity(world: &mut World, stand: Entity) -> Option<Entity> {
    let path = prefab(world, stand, "IOSubEntity");
    let id = world.resource::<crate::truth::Prefabs>().id_of(&path)?;
    let stand_prefab = world.get::<Networkable>(stand)?.prefab_id;
    let local = world.resource::<crate::truth::Prefabs>().field_poses.get(stand_prefab, "IOSubEntitySpawnPos").map_or((PVec3::ZERO, Quat::IDENTITY), |p| (p.position, p.rotation));
    let pos = crate::math::Vec3::new(local.0.x, local.0.y, local.0.z);
    // TODO(exact): enableSaving copied from the stand; SetParent before Spawn
    let child = crate::entity::spawn::create_entity_rotated(world, id, pos, local.1)?;
    set_parent(world, child, Some(stand), 0, false, false);
    world.entity_mut(stand).insert(crate::entity::NetworkDirty);
    Some(child)
}

/// port: CargoShip.SpawnSubEntities — returns `cameraEntities`.
#[crate::probe::hit]
pub fn spawn_sub_entities(world: &mut World, e: Entity, points: &SubEntityPoints, loading_save: bool, escape_boat_rhib: bool) -> Vec<Entity> {
    if !loading_save {
        let path = prefab(world, e, if escape_boat_rhib { "escapeBoatPrefab" } else { "primitiveEscapeBoatPrefab" });
        if let Some(boat) = create(world, &path, points.escape_boat, e) {
            set_to_kinematic(world, boat);
            if is(world, boat, "RHIB") {
                rhib_add_fuel(world, boat, 50);
            }
        }
    }
    let mic_path = prefab(world, e, "microphonePrefab");
    if let Some(stand) = create(world, &mic_path, points.microphone, e) {
        // TODO(exact): microphoneStand.enableSaving = false
        let mut io = microphone_spawn_child_entity(world, stand);
        let speaker = prefab(world, e, "speakerPrefab");
        for &p in &points.speakers {
            let s = create(world, &speaker, p, e);
            // TODO(exact): io.outputs[0].connectedTo = s, s.inputs[0].connectedTo = io (rsf-io graph)
            io = s.or(io);
        }
        // TODO(exact): ioEntity.MarkDirtyForceUpdateOutputs on the stand's IO entity
        let _ = io;
    }
    let mut cameras = Vec::new();
    let cam = prefab(world, e, "cctvCameraPrefab");
    for (pos, rot, _ident, _look_at) in &points.cameras {
        if let Some(c) = create(world, &cam, (*pos, *rot), e) {
            // TODO(exact): enableSaving = false, rcIdentifier = cameraIdentifier, SetLookingAtPoint
            cameras.push(c);
        }
    }
    cameras
}

/// SpawnSubEntities' escape-boat part for a ship whose children the template spawned: once the boat's
/// own subtree is spawned (before the microphone stand, so the fuel item takes the next net id).
pub fn escape_boat_spawned(world: &mut World, ship: Entity, child: Entity) {
    if !is(world, ship, "CargoShip") || !is(world, child, "RHIB") {
        return;
    }
    set_to_kinematic(world, child);
    rhib_add_fuel(world, child, 50);
    let prefab = world.get::<Networkable>(child).map_or(0, |n| n.prefab_id);
    if let Some((rate, _)) = world.resource::<crate::truth::Prefabs>().get(prefab).and_then(|p| p.position_tick) {
        crate::item_physics::net_position::start_fixed_step(world, child, rate);
    }
}

/// SpawnSubEntities' IO part for a ship whose children the template spawned: the stand's IO entity
/// output 0 → the first speaker's input 0, each speaker on to the next (speakerPoints order = add
/// order), then `MarkDirtyForceUpdateOutputs` on the stand's IO entity.
pub fn link_speakers(world: &mut World, ship: Entity) {
    if !is(world, ship, "CargoShip") {
        return;
    }
    let kids = crate::children::children_of(world, ship);
    let Some(stand) = kids.iter().copied().find(|&c| is(world, c, "MicrophoneStand")) else { return };
    let mut near = kids.clone();
    near.extend(crate::children::children_of(world, stand));
    let w: &World = world;
    let on_stand = |c: Entity| is(w, c, "IOEntity") && crate::entity::hierarchy_port::get_parent_entity(w, c) == Some(stand);
    let Some(mic) = near.into_iter().find(|&c| on_stand(c)) else { return };
    let speakers = kids.into_iter().filter(|&c| is(w, c, "ConnectedSpeaker"));
    let chain: Vec<u64> = std::iter::once(mic).chain(speakers).filter_map(|e| crate::io::node_id(w, e)).collect();
    let wires: Vec<(u64, usize, u64, i32)> = chain.windows(2).map(|w| (w[0], 0, w[1], 0)).collect();
    crate::io::map_wires::wire_map(world, &wires);
    if let Some(&id) = chain.first() {
        crate::io::with_io(world, |io| rsf_io::base::mark_dirty_force_update_outputs(io, id));
    }
}

/// port: CargoShip.UpdateCameraNetworkGroups
#[crate::probe::hit]
pub fn update_camera_network_groups(world: &mut World, camera_entities: Option<&[Entity]>) {
    let Some(cams) = camera_entities else { return };
    for &c in cams {
        if alive(world, c) && world.get::<Networkable>(c).is_some() {
            crate::entity::regroup::update_world_entity_group(world, c);
        }
    }
}

/// port: CargoShip.RefreshActiveLayout — `layouts[i].SetActive(layoutChoice == i)`; the server's
/// `containerDestinations` are the active layout's.
#[crate::probe::hit]
pub fn refresh_active_layout(layouts: usize, layout_choice: u32) -> Vec<bool> {
    // TODO(exact): GetComponentsInChildren<CargoShipContainerDestination> of the active layout
    (0..layouts).map(|i| layout_choice as usize == i).collect()
}
