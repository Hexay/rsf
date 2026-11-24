//! Spawning a root's template children (`templates`): each as a fresh entity of its prefab with
//! vanilla's initial network state, world pose from the root's, the parent's network group (a loose
//! one: its recorded special group, else its own cell) and its type's `ServerInit`.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::SpawnedBy;
use super::templates::{Attach, ChildDef, ChildTemplates};
use crate::building::geom::{mul, rot};
use crate::entity::groups::switch_group;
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
/// child. Call after the root's own `ServerInit`.
pub fn spawn_for(world: &mut World, root: Entity) {
    // its lift (its only template child) is PostMapEntitySpawn's: entity::map_post
    if crate::deployable::ctx::is(world, root, "ElevatorStatic") {
        return;
    }
    // a portal dungeon's sub-entities are spawn_group::dungeon_fresh's
    if ["HalloweenDungeon", "ProceduralDynamicDungeon"].iter().any(|t| crate::deployable::ctx::is(world, root, t)) {
        return;
    }
    spawn_filtered(world, root, |d| !d.skip);
    crate::deployable::quarry::children_spawned(world, root);
    crate::deployable::electric::computer::link_io(world, root);
    crate::base::oven_model::electric_server_init(world, root);
    crate::deployable::signs::frame_io::link_io(world, root);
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
    spawn_filtered(world, root, |d| !d.skip && (d.marker || d.embedded || matches!(d.attach, Attach::Parent { index, .. } if index > 0)));
}

/// Whether `root`'s type spawns template children of its own (a vehicle's seats, a workcart's
/// parts): [`spawn_for_group`] then spawns all of them through [`spawn_for`].
pub fn spawns_own(world: &World, root: Entity) -> bool {
    let own = |d: &ChildDef| !d.skip && !d.embedded && !d.marker && matches!(d.attach, Attach::Parent { index: 0, .. });
    let prefab = crate::entity::spawn::template_id(world, root);
    prefab.and_then(|p| world.get_resource::<ChildTemplates>()?.get(p)).is_some_and(|defs| defs.iter().any(own))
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
    for d in defs.iter() {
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
        let at = Made { e: root, pos: frame.pos + rot(frame.rot, d.pos), rot: mul(frame.rot, d.rot) };
        let m = spawn_one(world, d, at, parent, root);
        if let (Attach::Parent { index: 0, .. }, Some(m)) = (d.attach, m) {
            crate::vehicle::attached_modules::added(world, root, m.e);
        }
        if let (Some(c), Some(m)) = (condition, m) {
            crate::vehicle::modular_car::set_up_module(world, m.e, c);
        }
        made.push(m);
    }
    let mut kids: Vec<Vec<Entity>> = vec![Vec::new(); made.len()];
    for (j, d) in defs.iter().enumerate() {
        if let (Attach::Parent { index, .. }, Some(m)) = (d.attach, made[j + 1]) {
            kids[index].push(m.e);
        }
    }
    for (m, k) in made.iter().zip(&kids) {
        if let Some(m) = m {
            crate::vehicle::spawned::link(world, m.e, k);
        }
    }
}

fn spawn_one(world: &mut World, d: &ChildDef, at: Made, parent: Option<(Made, u32)>, root: Entity) -> Option<Made> {
    let info = world.resource::<Prefabs>().get(d.prefab)?.clone();
    let id = world.resource_mut::<NetIds>().take();
    let mut disk = d.disk.clone();
    disk.parent = None;
    disk.storage_box = None;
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
    world.resource_mut::<NetIndex>().0.insert(id, e);
    // A special group wins over the parent's: a map marker is global wherever its parent is.
    let group = match (d.special_group, parent) {
        (Some(g), _) => Some(g),
        (None, Some((p, _))) => world.get::<Networkable>(p.e).and_then(|n| n.group),
        (None, None) => None,
    }
    .unwrap_or_else(|| crate::entity::regroup::grid_group(world, e));
    switch_group(world, e, group);
    let parented = parent.map(|(p, bone)| Parented { parent: p.e, bone, local_pos: d.pos, local_rot: d.rot });
    match parented {
        Some(p) => {
            world.entity_mut(e).insert(SpawnedBy(p.parent));
        }
        None => {
            if d.dies_with_root {
                world.entity_mut(e).insert(SpawnedBy(root));
            }
            crate::entity::colliders::add_colliders(world, e);
        }
    }
    crate::lifecycle::server_init(world, e);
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
            crate::vehicle::ballista::on_parent_changing(world, e, p.parent);
            crate::entity::network::send_network_update_immediate(world, e);
        }
        None => crate::entity::network::send_network_update_immediate(world, e),
    }
    crate::lifecycle::spawned(world, e);
    if parented.is_some() {
        crate::entity::child_colliders::add(world, e);
    }
    Some(Made { e, ..at })
}
