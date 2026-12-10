//! `TreeEntity`'s tree addition: a natural beehive some oaks draw at `ServerInit` (not saved) and
//! that dies with the tree. A replay's window save lacks vanilla's (drawn at its boot): they come
//! as unsaved world pins, and [`link_restored`] gives each its tree.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::entity::bounds::scale_of;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::math::unity::builtins::euler3 as euler;
use crate::math::unity::transform::{Local, transform_point};
use crate::truth::Prefabs;
use crate::truth::tree_fields::TreeAdditionDef;

/// `TreeEntity.treeAdditionRef`.
#[derive(Component, Debug, Clone, Copy)]
pub struct TreeAdditionRef(pub Entity);

const SITE: &str = "TreeEntity.TryAddTreeAddition";

/// A pinned addition this far from its tree's spawn point still belongs to it (float noise).
const LINK_DISTANCE: f32 = 0.01;

fn def(world: &World, tree: Entity) -> Option<TreeAdditionDef> {
    let id = world.get::<Networkable>(tree)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.fields.resource.as_ref()?.tree_addition.clone()
}

/// `transform.TransformPoint(treeAdditionSpawnPosition)` and `rotation * Euler(…)`, as Euler degrees.
fn spawn_pose(world: &World, tree: Entity, d: &TreeAdditionDef) -> (Vec3, Vec3) {
    let tf = world.get::<Transform>(tree).copied().unwrap_or_default();
    let rot = crate::entity::bounds::transform_rotation(world, tree);
    let tree_pose = Local { position: PVec3::from(tf.position), rotation: rot, scale: scale_of(world, tree) };
    let [x, y, z] = d.position;
    let at = transform_point(&[tree_pose], rsf_physics::v3(x, y, z));
    let [rx, ry, rz] = d.rotation;
    let r = crate::math::rot::euler_angles(rot.mul_native(euler(rx, ry, rz)));
    (at.into(), r.into())
}

/// port: TreeEntity.TryAddTreeAddition — `Random.value ≤ treeAdditionSpawnChance` spawns it.
#[crate::probe::hit]
pub fn try_add(world: &mut World, tree: Entity) {
    let Some(d) = def(world, tree) else { return };
    let Some(prefab) = world.resource::<Prefabs>().id_of(&d.prefab) else { return };
    // RandTapAll captures (det boot pins) record the roll as a site of its own; older taps record
    // the whole TreeEntity.ServerInit as one call, the roll its 2nd draw.
    let roll = if crate::rand::recorded(world, SITE) { crate::rand::value(world, SITE) } else { crate::rand::value_as(world, super::tree::SERVER_INIT, SITE) };
    // A replay's outcome is vanilla's: its addition is a world pin of its own (`link_pinned`).
    if world.get_resource::<super::pins::SpawnPins>().is_some_and(super::pins::SpawnPins::pins_world) {
        link(world);
        return;
    }
    if roll > d.chance || world.get::<TreeAdditionRef>(tree).is_some() {
        return;
    }
    let (at, rot) = spawn_pose(world, tree, &d);
    // vanilla's call spans the hive's draws (DecayEntity variance, its loot): they draw from it
    // nested, and it ends here for the next tree's to open fresh.
    let hive = crate::rand::with_nested(world, SITE, |w| crate::entity::spawn::create_entity(w, prefab, at, rot));
    crate::rand::end_call(world, SITE);
    if let Some(a) = hive {
        crate::persist::save_list::disable_saving(world, a);
        world.entity_mut(tree).insert(TreeAdditionRef(a));
    }
}

/// port: TreeEntity.TryKillTreeAddition — a combat entity `Die()`s (its `OnDied`), else `Kill(Gib)`.
#[crate::probe::hit]
pub fn try_kill(world: &mut World, tree: Entity) {
    let Some(TreeAdditionRef(a)) = world.entity_mut(tree).take::<TreeAdditionRef>() else { return };
    if world.get::<Networkable>(a).is_none() {
        return;
    }
    if world.get::<crate::combat::hurt::Combat>(a).is_none() {
        return crate::entity::kill::kill_mode(world, a, rsf_net::DestroyMode::GIB);
    }
    if crate::combat::hurt::die(world, a) {
        crate::melee::on_died(world, a, &crate::combat::hit::HitInfo::default());
    }
}

/// port: NaturalBeehive.OnDied — `SpawnSwarm` (`beeSwarmPrefab` at the hive, identity
/// rotation) before `LootContainer.OnDied`. TODO: `BeeSwarmAI` (target, steer, stings) is not
/// ported; the swarm stands where it spawned.
#[crate::probe::hit]
pub fn natural_beehive_on_died(world: &mut World, hive: Entity) {
    let Some(info) = world.get::<Networkable>(hive).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else { return };
    if !info.is("NaturalBeehive") {
        return;
    }
    let swarm = info.fields.storage.as_ref().and_then(|s| s.bee_swarm_prefab.clone());
    let Some(prefab) = swarm.and_then(|p| world.resource::<Prefabs>().id_of(&p)) else { return };
    let at = world.get::<Transform>(hive).map(|t| t.position).unwrap_or_default();
    crate::entity::spawn::create_entity(world, prefab, at, Vec3::default());
}

/// Startup: each pinned addition joins the tree whose spawn point it sits at.
pub fn link_restored(world: &mut World) {
    let linked = link(world);
    tracing::debug!("tree additions: {linked} linked");
}

/// A replay's addition placed from a world pin joins its tree (spawned before or after it).
pub fn link_pinned(world: &mut World, e: Entity) {
    if world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is("NaturalBeehive")) {
        link(world);
    }
}

/// Links every unlinked addition to the unlinked tree whose spawn point it sits at; returns how many.
fn link(world: &mut World) -> usize {
    let mut trees = world.query_filtered::<Entity, (With<Networkable>, Without<TreeAdditionRef>)>();
    let trees: Vec<Entity> = trees.iter(world).collect();
    let mut points = Vec::new();
    for t in trees {
        if let Some(d) = def(world, t)
            && let Some(p) = world.resource::<Prefabs>().id_of(&d.prefab)
        {
            points.push((t, p, PVec3::from(spawn_pose(world, t, &d).0)));
        }
    }
    if points.is_empty() {
        return 0;
    }
    let taken: Vec<Entity> = world.query::<&TreeAdditionRef>().iter(world).map(|r| r.0).collect();
    let prefabs: Vec<u32> = points.iter().map(|&(_, p, _)| p).collect();
    let mut q = world.query::<(Entity, &Networkable, &Transform)>();
    let adds: Vec<(Entity, u32, PVec3)> = q
        .iter(world)
        .filter(|(e, n, _)| prefabs.contains(&n.prefab_id) && !taken.contains(e))
        .map(|(e, n, tf)| (e, n.prefab_id, tf.position.into()))
        .collect();
    let mut linked = 0;
    for (a, prefab, at) in adds {
        let tree = points.iter().position(|&(_, p, s)| p == prefab && (s - at).length() < LINK_DISTANCE);
        if let Some(i) = tree {
            world.entity_mut(points.swap_remove(i).0).insert(TreeAdditionRef(a));
            linked += 1;
        }
    }
    linked
}
