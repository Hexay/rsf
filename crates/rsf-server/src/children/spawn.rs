//! Spawning a root's template children (`templates`): each as a fresh entity of its prefab with
//! vanilla's initial network state, world pose from the root's, the parent's network group (a loose
//! one: its recorded special group, else its own cell) and its type's `ServerInit`.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::SpawnedBy;
use super::templates::{Attach, ChildDef, ChildTemplates};
use crate::building::geom::{mul, rot};
use crate::deployable::signs::access;
use crate::entity::groups::{switch_group, switch_group_then};
use crate::entity::saved::Restored;
use crate::entity::{NetIds, NetIndex, Networkable, Transform};
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::weapons::world_object::{Parented, euler_of};

#[derive(Clone, Copy)]
struct Made {
    e: Entity,
    pos: PVec3,
    rot: Quat,
}

/// The ServerInit spawns of `root`'s type (`entity.spawn`, a planner placement): every template
/// child. Call after the root's own `ServerInit` and first network update.
pub fn spawn_for(world: &mut World, root: Entity) {
    spawn_all(world, root, false);
}

/// The children `root`'s own ServerInit makes, for one run by itself ([`SERVER_INIT_SPAWNERS`]).
pub fn spawn_in_server_init(world: &mut World, root: Entity) {
    spawn_all(world, root, true);
}

/// Types whose `ServerInit` spawns their template child (`SpawnIOEnt`, `SpawnWaterStorage`, `SpawnOven`, `CreatePrivilege`,
/// `SpawnStirMount`, `SpawnLightSubEntities`, `SpawnFuelStorage`, `SpawnPreassignedModules`, `CreateMapMarker`). BaseVehicle's
/// seats come from `Spawn` after `base.Spawn()` (BaseVehicle.cs:820), so after the first snapshot, as [`spawn_for`].
const SERVER_INIT_SPAWNERS: [&str; 12] = [
    "DeliveryDrone",
    "ComputerStation",
    "ShutterFrame",
    "FlagTogglePhotoFrame",
    "ElectricOven",
    "HitchTrough",
    "CookingWorkbench",
    "SteeringWheel",
    "BiofuelGenerator",
    "WeaponRack",
    "SatelliteControlComputer",
    "ModularCar",
];

/// Which part of `BaseEntity.Spawn` makes the children.
#[derive(Clone, Copy, PartialEq)]
enum Phase {
    /// `ServerInit`: they wait for the root's group
    ServerInit,
    /// `BroadcastOnParentSpawning` of a root that had a [`Phase::ServerInit`]
    ParentSpawning,
    /// everything, after the first update
    After,
}

fn on_parent_spawning(d: &ChildDef) -> bool {
    d.embedded && matches!(d.attach, Attach::Parent { index: 0, .. })
}

/// port: BaseNetworkable.Spawn from ServerInit's child spawns on: `root`'s template children and
/// `first_update` (its `SendNetworkUpdateImmediate` and what follows it). For a type whose ServerInit
/// spawns them they come first, groupless until the root's group reaches them (`UpdateNetworkGroup` →
/// `OnNetworkGroupChange`), so the root's first snapshot carries their links and their own Spawn sends
/// reach no one; those nested in its prefab still follow. Else [`spawn_for`] after `first_update`.
#[crate::probe::hit]
pub fn spawn_with_first_update(world: &mut World, root: Entity, first_update: impl FnOnce(&mut World)) {
    // TODO(exact): a preset car's modules (`modular_preset::spawn_modules`) come in ServerInit too
    let in_server_init = SERVER_INIT_SPAWNERS.iter().any(|t| crate::deployable::ctx::is(world, root, t)) && !crate::vehicle::modular_preset::has_preset(world, root);
    if in_server_init {
        spawn_all(world, root, true);
        first_update(world);
        // a child of one ServerInit made has no parent in this pass, so it is skipped
        spawn_filtered_in(world, root, |d| !d.skip && (on_parent_spawning(d) || matches!(d.attach, Attach::Parent { index, .. } if index > 0)), Phase::ParentSpawning);
    } else {
        first_update(world);
        spawn_all(world, root, false);
    }
}

fn spawn_all(world: &mut World, root: Entity, in_server_init: bool) {
    // its lift (its only template child) is PostMapEntitySpawn's: entity::map_post
    if crate::deployable::ctx::is(world, root, "ElevatorStatic") {
        return;
    }
    // a portal dungeon's sub-entities are spawn_group::dungeon_fresh's
    if ["HalloweenDungeon", "ProceduralDynamicDungeon"].iter().any(|t| crate::deployable::ctx::is(world, root, t)) {
        return;
    }
    if in_server_init {
        spawn_filtered_in(world, root, |d| !d.skip && !on_parent_spawning(d), Phase::ServerInit);
    } else {
        spawn_filtered_in(world, root, |d| !d.skip, Phase::After);
    }
    crate::deployable::quarry::children_spawned(world, root);
    crate::deployable::market::marketplace::children_spawned(world, root);
    crate::deployable::electric::computer::link_io(world, root);
    crate::base::oven_model::electric_server_init(world, root);
    crate::deployable::signs::frame_io::link_io(world, root);
    crate::events::cargo::sub_entities_port::link_speakers(world, root);
    crate::vehicle::engine::wagon_crates::spawn(world, root);
}

/// A spawn group's spawn: its map marker (a hackable crate's `CreateMapMarker`) and, port:
/// BaseEntity.Spawn's `BroadcastOnParentSpawning`, the entities nested in its prefab
/// (`OnParentSpawning`: dwellings' sofas) with what their own ServerInit spawns. A root whose
/// type spawns children of its own (a vehicle's seats: a dock's rowboat, a boat group's RHIB)
/// gets all of them ([`spawn_for`]); loose non-marker templates of a dwelling are its spawn
/// groups' (not ServerInit's). Call after the root's ServerInit.
pub fn spawn_for_group(world: &mut World, root: Entity) {
    let prefab = crate::entity::spawn::template_id(world, root);
    if prefab.and_then(|p| world.get_resource::<ChildTemplates>()?.get(p)).is_none() {
        return;
    }
    if spawns_own(world, root) {
        return spawn_for(world, root);
    }
    let keep = |d: &ChildDef| !d.skip && (d.marker || d.embedded || matches!(d.attach, Attach::Parent { index, .. } if index > 0));
    // TODO(exact): a root with embedded children too makes them after its group, its markers before
    let only_markers = prefab.and_then(|p| world.get_resource::<ChildTemplates>()?.get(p)).is_some_and(|t| t.iter().filter(|d| keep(d)).all(|d| d.marker && d.special_group.is_some()));
    if only_markers {
        crate::entity::group_order::after_markers(world, root, |w| spawn_filtered(w, root, keep));
    } else {
        spawn_filtered(world, root, keep);
    }
}

/// Whether `root`'s type spawns template children of its own (a vehicle's seats, a workcart's
/// parts): [`spawn_for_group`] then spawns all of them through [`spawn_for`].
fn spawns_own(world: &World, root: Entity) -> bool {
    let own = |d: &ChildDef| !d.skip && !d.embedded && !d.marker && matches!(d.attach, Attach::Parent { index: 0, .. });
    let prefab = crate::entity::spawn::template_id(world, root);
    prefab.and_then(|p| world.get_resource::<ChildTemplates>()?.get(p)).is_some_and(|defs| defs.iter().any(own))
}

/// Whether all [`spawn_for_group`] spawns for `root` follows base.Spawn's first update (BaseEntity.Spawn's
/// `BroadcastOnParentSpawning`, `BaseVehicle.SpawnSubEntities`); a map marker is its ServerInit's.
// TODO(exact): a root with both spawns its embedded children before the update too
pub fn after_first_update(world: &World, root: Entity) -> bool {
    let prefab = crate::entity::spawn::template_id(world, root);
    let marker = prefab.and_then(|p| world.get_resource::<ChildTemplates>()?.get(p)).is_some_and(|defs| defs.iter().any(|d| !d.skip && d.marker));
    !marker || spawns_own(world, root)
}

/// `root`'s template children of class `class` only (a loaded root making a missing one again).
pub fn spawn_class(world: &mut World, root: Entity, class: &str) {
    let ids: Vec<u32> = {
        let (Some(t), Some(n)) = (world.get_resource::<ChildTemplates>(), world.get::<Networkable>(root)) else { return };
        let prefabs = world.resource::<Prefabs>();
        t.get(n.prefab_id).iter().flat_map(|d| d.iter()).map(|d| d.prefab).filter(|&p| prefabs.get(p).is_some_and(|i| i.is(class))).collect()
    };
    if !ids.is_empty() {
        spawn_filtered(world, root, |d| !d.skip && ids.contains(&d.prefab));
    }
}

pub(super) fn spawn_filtered(world: &mut World, root: Entity, keep: impl Fn(&ChildDef) -> bool) {
    spawn_filtered_in(world, root, keep, Phase::After);
}

/// `phase`: see [`spawn_with_first_update`].
fn spawn_filtered_in(world: &mut World, root: Entity, keep: impl Fn(&ChildDef) -> bool, phase: Phase) {
    let in_server_init = phase == Phase::ServerInit;
    let Some(prefab) = crate::entity::spawn::template_id(world, root) else {
        return;
    };
    let Some(defs) = world.get_resource::<ChildTemplates>().and_then(|t| t.get(prefab)) else {
        return;
    };
    let Some(pos) = world.get::<Transform>(root).map(|t| PVec3::from(t.position)) else {
        return;
    };
    let base = Made { e: root, pos, rot: crate::entity::bounds::rotation_of(world, root) };
    let mut made = vec![Some(base)];
    let preset = crate::vehicle::modular_preset::has_preset(world, root);
    if preset {
        crate::vehicle::modular_preset::spawn_modules(world, root);
    }
    let module = |world: &World, d: &ChildDef| {
        preset && matches!(d.attach, Attach::Parent { index: 0, .. }) && world.resource::<Prefabs>().get(d.prefab).is_some_and(|p| p.is("BaseVehicleModule"))
    };
    let hide_markers = crate::deployable::display::vending_marker::in_unopened_deep_sea(world, pos);
    let then_parent = SPAWN_THEN_PARENT.iter().any(|t| crate::deployable::ctx::is(world, root, t));
    let mut top: Option<Entity> = None;
    let scales = crate::entity::nested_colliders::detached_scales(world, root, &defs);
    for d in defs.iter() {
        if matches!(d.attach, Attach::Parent { index: 0, .. } | Attach::Loose)
            && let Some(t) = top.take()
        {
            crate::events::cargo::sub_entities_port::escape_boat_spawned(world, root, t);
        }
        if hide_markers && crate::deployable::display::vending_marker::is_marker(world, d.prefab) {
            made.push(None);
            continue;
        }
        let parent = match d.attach {
            Attach::Parent { index, bone } => match made.get(index).copied().flatten() {
                Some(p) => Some((p, bone)),
                None => {
                    made.push(None);
                    continue;
                }
            },
            Attach::Loose => None,
        };
        if !keep(d) || module(world, d) {
            made.push(None);
            continue;
        }
        let condition = if matches!(d.attach, Attach::Parent { index: 0, .. }) {
            crate::vehicle::modular_car::before_module(world, root, d.prefab, None)
        } else {
            None
        };
        let frame = parent.map_or(base, |(p, _)| p);
        // VendingMachine.UpdateMapMarker's CreateEntity(…, Quaternion.identity): the marker never turns with its machine
        let turn = if crate::deployable::display::vending_marker::is_marker(world, d.prefab) { Quat::IDENTITY } else { mul(frame.rot, d.rot) };
        let at = match crate::io::purifier::unparented_storage(world, root, d) {
            Some(pos) => Made { e: root, pos, rot: d.rot },
            None if let Some(at) = detached_pose(world, d, base) => at,
            None => Made { e: root, pos: frame.pos + rot(frame.rot, d.pos), rot: turn },
        };
        let m = match parent {
            Some((p, bone)) if p.e == root && !d.embedded && then_parent => spawn_then_parent(world, d, p, bone, root),
            _ => {
                let keeper = d.keeper.and_then(|k| made.get(k).copied().flatten()).map(|k| k.e);
                spawn_one(world, d, (at, scales.get(&(made.len() - 1)).copied()), parent, root, in_server_init, keeper)
            }
        };
        if let (Some((p, _)), Some(m)) = (parent, m) {
            crate::deployable::small::legacy_shelter::on_child_added(world, p.e, m.e);
        }
        if let (Attach::Parent { index: 0, .. }, Some(m)) = (d.attach, m) {
            crate::vehicle::attached_modules::added(world, root, m.e);
        }
        if let (Some(c), Some(m)) = (condition, m) {
            crate::vehicle::modular_car::set_up_module(world, m.e, c);
            crate::vehicle::modular_car::refresh_after_set_up(world, m.e);
        }
        if let (Attach::Parent { index: 0, .. }, Some(m)) = (d.attach, m) {
            top = Some(m.e);
        }
        made.push(m);
    }
    if let Some(t) = top {
        crate::events::cargo::sub_entities_port::escape_boat_spawned(world, root, t);
    }
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); made.len()];
    for (j, d) in defs.iter().enumerate() {
        if let (Attach::Parent { index, .. }, Some(_)) = (d.attach, made[j + 1]) {
            kids[index].push(j + 1);
        }
    }
    // the root keeps the links of its ServerInit's pass
    let linked = usize::from(phase == Phase::ParentSpawning);
    for (m, k) in made.iter().zip(&kids).skip(linked) {
        if let Some(m) = m {
            let k: Vec<Entity> = k.iter().filter_map(|&j| made[j].map(|c| c.e)).collect();
            crate::vehicle::spawned::link(world, m.e, &k);
        }
    }
    if let Some(g) = world.get::<Networkable>(root).and_then(|n| n.group).filter(|_| in_server_init) {
        inherit_group(world, &made, &kids, 0, g);
    }
    if defs.iter().any(|d| d.embedded && keep(d)) {
        crate::entity::nested_colliders::settle(world, root);
    }
    let made: Vec<Option<Entity>> = made.iter().skip(1).map(|m| m.map(|m| m.e)).collect();
    super::sibling_links::link(world, root, &defs, &made);
}

/// port: BaseNetworkable.OnNetworkGroupChange — the children of `made[i]` (a drone's global marker too) join `group`, each
/// before its own children and queued to the viewers after them (Networkable.SwitchGroup's order).
#[crate::probe::hit]
fn inherit_group(world: &mut World, made: &[Option<Made>], kids: &[Vec<usize>], i: usize, group: u32) {
    for &j in &kids[i] {
        let Some(m) = made[j] else { continue };
        let global = world.get::<crate::entity::groups::GlobalBroadcast>(m.e).is_some();
        if world.get::<Networkable>(m.e).is_some_and(|n| n.group.is_none() || global) {
            let group = if crate::entity::regroup::inherits_network_group(world, m.e) { group } else { crate::entity::regroup::grid_group(world, m.e) };
            switch_group_then(world, m.e, group, |w| inherit_group(w, made, kids, j, group));
        }
    }
}

/// port: Transform.SetParent(Transform,bool) — `SetParent(null, true)`: a nested child that leaves its root keeps the world
/// pose its nodes give it.
#[crate::probe::hit]
fn detached_pose(world: &World, d: &ChildDef, root: Made) -> Option<Made> {
    use super::templates::Reparent;
    use crate::math::unity::transform::{self, Local};
    let Some(Reparent::Nodes { via, local }) = d.reparent.as_ref().filter(|_| matches!(d.attach, Attach::Loose)) else { return None };
    let at = Local { position: root.pos, rotation: root.rot, scale: crate::entity::bounds::scale_of(world, root.e) };
    let chain: Vec<Local> = std::iter::once(at).chain(via.iter().copied()).chain([*local]).collect();
    Some(Made { e: root.e, pos: transform::world_position(&chain), rot: transform::world_rotation(&chain) })
}

/// port: Transform.SetParent(Transform,bool) — `worldPositionStays: true`: the local position `OnParentSpawning`
/// leaves: the prefab's world position through its non-entity nodes, unwound by the parent. Without such
/// nodes the transform parent is unchanged and Unity keeps the local pose (`d.pos`). The parent's own
/// spawn pose (a replay may already have moved a fresh body to its later sighting: `vehicle::track::spawn_pose`).
#[crate::probe::hit]
fn kept_local_pos(world: &mut World, parent: Made, bone: u32, d: &ChildDef) -> PVec3 {
    use super::templates::Reparent;
    use crate::math::unity::transform::{self, Local};
    let Some(r) = &d.reparent else { return d.pos };
    let (pos, rot) = crate::vehicle::track::spawn_pose(world, parent.e).map_or((parent.pos, parent.rot), |(p, q)| (PVec3::from(p), q));
    let p = Local { position: pos, rotation: rot, scale: PVec3::ONE };
    match r {
        Reparent::Nodes { via, local } => {
            let chain: Vec<Local> = std::iter::once(p).chain(via.iter().copied()).chain([*local]).collect();
            transform::inverse_transform_point(&[p], transform::world_position(&chain))
        }
        Reparent::BoneSeat(offset) => {
            crate::truth::bones::tree(world);
            super::seat_pose::bone_seat_local(world, parent.e, p, bone, *offset).unwrap_or(d.pos)
        }
    }
}

/// Types whose `Spawn` spawns its child at the world's origin and parents it afterwards.
const SPAWN_THEN_PARENT: [&str; 4] = ["SlotMachine", "Lift", "ProceduralLift", "DeliveryDrone"];

/// `CreateEntity` without a pose, `Spawn`, then `SetParent(this, bone)`: the child joins its cell at the origin
/// and changes group.
/// port: SlotMachine.Spawn
/// port: Lift.Spawn
/// port: ProceduralLift.Spawn
/// port: DeliveryDrone.CreateMapMarker
#[crate::probe::hit]
fn spawn_then_parent(world: &mut World, d: &ChildDef, parent: Made, bone: u32, root: Entity) -> Option<Made> {
    let origin = Made { e: root, pos: d.pos, rot: d.rot };
    let made = spawn_one(world, d, (origin, None), None, root, false, None)?;
    super::parenting::set_parent(world, made.e, Some(parent.e), bone, false, false);
    crate::deployable::games::slot_machine::set_storage(world, parent.e, made.e);
    let t = world.get::<Transform>(made.e)?;
    Some(Made { pos: t.position.into(), rot: crate::entity::bounds::rotation_of(world, made.e), ..made })
}

/// `keeper`: [`ChildDef::keeper`]'s entity.
fn spawn_one(world: &mut World, d: &ChildDef, (at, scale): (Made, Option<PVec3>), parent: Option<(Made, u32)>, root: Entity, in_server_init: bool, keeper: Option<Entity>) -> Option<Made> {
    let info = world.resource::<Prefabs>().get(d.prefab)?.clone();
    crate::npc::pins::yield_to_own(world, None, d.prefab);
    let id = world.resource_mut::<NetIds>().take();
    let mut disk = d.disk.clone();
    disk.parent = None;
    disk.storage_box = None;
    // NPCMissionProvider.ServerInit's AssignMissions(ProviderID(), ..): the template carries the dumped world's provider
    if let (Some(m), Some(n)) = (disk.mission_map_marker.as_mut(), world.get::<Networkable>(root)) {
        m.mission_provider_net_id = rsf_proto::generated::global::NetworkableId(n.id.0);
    }
    let net = Networkable {
        id,
        prefab_id: d.prefab,
        group: None,
        creation_frame: world.resource::<SimTime>().frame,
    };
    let tf = Transform {
        position: at.pos.into(),
        rotation: euler_of(at.rot).into(),
    };
    let restored = Restored(crate::entity::saved::network_form(&disk, &info));
    let e = if d.saved {
        world.spawn((net, tf, restored)).id()
    } else {
        world.spawn((net, tf, restored, crate::persist::save_list::Unsaved)).id()
    };
    if let Some(s) = scale {
        world.entity_mut(e).insert(crate::entity::bounds::EntityScale(s));
    }
    // CookingWorkbench.SpawnOven's and CreateMapMarker's `OwnerID = base.OwnerID`
    if ["CookingWorkbench", "DeliveryDrone"].iter().any(|t| crate::deployable::ctx::is(world, root, t)) {
        let owner = access::owner(world, root);
        access::set_owner(world, e, owner);
    }
    world.resource_mut::<NetIndex>().0.insert(id, e);
    if let Some((p, _)) = parent.filter(|_| d.saved && !d.embedded) {
        super::mount_points::saved_as_vehicle(world, e, p.e);
    }
    if info.is("NPCPlayer") {
        crate::npc::pins::own_spawned(world, e);
    }
    // A special group wins over the parent's: a map marker is global wherever its parent is.
    let parent_group = parent.map(|(p, _)| (p.e, world.get::<Networkable>(p.e).and_then(|n| n.group)));
    let group = match (d.special_group, parent_group) {
        (Some(g), _) => Some(g),
        // ServerInit's children wait for the root's UpdateNetworkGroup (inherit_group)
        (None, Some((p, g))) if in_server_init && (p == root || g.is_none()) => None,
        (None, Some((p, Some(g)))) if crate::entity::networkable_port::should_children_inherit_network_group(world, p) => Some(g),
        (None, _) => Some(crate::entity::regroup::grid_group(world, e)),
    };
    if let Some(g) = group {
        switch_group(world, e, g);
    }
    let parented = parent.map(|(p, bone)| Parented { parent: p.e, bone, local_pos: kept_local_pos(world, p, bone, d), local_rot: d.rot });
    match parented {
        Some(p) => {
            world.entity_mut(e).insert(SpawnedBy(p.parent));
        }
        // `spawn_then_parent`'s: parented right after, and parented children have no colliders
        None if !matches!(d.attach, Attach::Loose) => {}
        None => {
            if d.dies_with_root {
                world.entity_mut(e).insert(SpawnedBy(root));
            }
            crate::entity::colliders::add_colliders(world, e);
        }
    }
    if d.embedded && let Some(scene) = crate::deployable::display::vending_defs::nested_scene(world, d) {
        world.entity_mut(e).insert(scene);
    }
    if let Some(k) = keeper {
        crate::npc::shopkeeper::attach_machine(world, k, e);
    }
    crate::entity::spawn::init_entity(world, e);
    if d.embedded {
        crate::loot::nested_allowed_items(world, e, &d.disk);
    }
    crate::spawn_group::boat::server_init(world, e, root);
    if let Some(p) = parented {
        crate::deployable::small::legacy_shelter::before_child_spawn(world, e, p.parent);
    }
    match parented {
        Some(p) if d.embedded => {
            // OnParentSpawning: Spawn's snapshot carries the prefab-local pose and no parent;
            // SetParent's update follows.
            world.entity_mut(e).insert(Transform { position: d.pos.into(), rotation: euler_of(d.rot).into() });
            crate::entity::network::send_network_update_immediate(world, e);
            world.entity_mut(e).insert((tf, p, crate::entity::NetworkDirty));
            crate::vehicle::ballista::on_parent_changing(world, e, p.parent);
        }
        Some(p) => {
            world.entity_mut(e).insert(p);
            super::seat_pose::follow_bone(world, e, d);
            crate::vehicle::ballista::on_parent_changing(world, e, p.parent);
            crate::entity::network::send_network_update_immediate(world, e);
        }
        None => crate::entity::network::send_network_update_immediate(world, e),
    }
    crate::lifecycle::spawned(world, e);
    if parented.is_some() {
        crate::base::bag::on_parent_changing(world, e);
        crate::entity::child_colliders::add(world, e);
    }
    Some(Made { e, ..at })
}
