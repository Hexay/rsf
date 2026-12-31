//! A group spawn's `SpawnPointInstance`: its group and point, retired when the entity dies; and a
//! window's group members, which a live save does not hold (see [`adopt_window`]).

use bevy_ecs::prelude::*;

use super::SpawnGroups;
use super::data::PointKind;
use crate::entity::{Networkable, Transform};

/// `SpawnPointInstance`: `live[group]`, `points[point]`.
#[derive(Component, Debug, Clone, Copy)]
pub struct Instance {
    pub group: usize,
    pub point: usize,
}

/// `HumanNPC.AdditionalLosBlockingLayer`: what its NPCSpawner's PostSpawnProcess set (0 outside one).
pub fn los_blocking_layer(world: &World, e: Entity) -> i32 {
    let Some(&Instance { group, .. }) = world.get::<Instance>(e) else { return 0 };
    world.get_resource::<SpawnGroups>().and_then(|s| s.live.get(group)).map_or(0, |l| l.def.los_blocking_layer)
}

#[crate::probe::hit]
/// port: SpawnPointInstance.Retire — `SpawnGroup.ObjectRetired`, then the point's
/// (`GenericSpawnPoint.ObjectRetired`: spawning active again; a radial point does nothing).
pub fn retire(world: &mut World, e: Entity) {
    let Some(Instance { group, point }) = world.entity_mut(e).take::<Instance>() else { return };
    let mut s = world.resource_mut::<SpawnGroups>();
    let l = &mut s.live[group];
    l.spawned.retain(|&(s, _)| s != e);
    l.objects_removed += 1;
    if l.def.points[point].kind != PointKind::Radial {
        l.free[point] = true;
    }
}

/// A window's live save has no `SpawnPointInstance`s: the groups' members are the window's
/// entities of a group prefab standing at a point (a dropped point anywhere below it, a radial
/// point within its radius), up to `maxPopulation`, oldest net id first. Mobile spawns that left
/// their point are not found. Only for groups still empty.
pub fn adopt_window(world: &mut World, groups: &[usize]) {
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    if !live {
        return;
    }
    let mut q = world.query_filtered::<(Entity, &Networkable, &Transform), Without<Instance>>();
    let mut ents: Vec<(u64, Entity, u32, crate::math::Vec3)> = q.iter(world).map(|(e, n, t)| (n.id.0, e, n.prefab_id, t.position)).collect();
    ents.sort_by_key(|x| x.0);
    for &g in groups {
        let l = &world.resource::<SpawnGroups>().live[g];
        if !l.spawned.is_empty() {
            continue;
        }
        let def = l.def.clone();
        let mut found = Vec::new();
        for &(_, e, prefab, pos) in &ents {
            if found.len() as i32 >= def.max_population || !def.prefabs.iter().any(|p| p.0 == Some(prefab)) {
                continue;
            }
            if let Some(i) = standing_at(&def, pos, |i| found.iter().any(|&(_, _, q)| q == i)) {
                found.push((e, prefab, i));
            }
        }
        if !found.is_empty() {
            tracing::debug!("spawn group {}: {} window members adopted", def.place, found.len());
        }
        for &(e, prefab, point) in &found {
            join(world, e, g, prefab, point);
        }
    }
}

/// A pinned spawn ours placed at vanilla's pose joins the registered, active group of `prefab`
/// with room whose free point is nearest it: a mobile spawn's first snapshot can be off its point.
pub fn adopt(world: &mut World, e: Entity, prefab: u32, pos: crate::math::Vec3) -> bool {
    let Some(s) = world.get_resource::<SpawnGroups>() else { return false };
    let hit = s
        .live
        .iter()
        .enumerate()
        .filter(|(_, l)| l.def.registered && l.def.active && (l.spawned.len() as i32) < l.def.max_population && l.def.prefabs.iter().any(|p| p.0 == Some(prefab)))
        .flat_map(|(g, l)| l.def.points.iter().enumerate().filter(|(i, p)| p.kind == PointKind::Radial || l.free[*i]).map(move |(i, p)| (g, i, (p.position.x - pos.x).powi(2) + (p.position.y - pos.y).powi(2) + (p.position.z - pos.z).powi(2))))
        .min_by(|a, b| a.2.total_cmp(&b.2));
    let Some((g, point, _)) = hit else { return false };
    join(world, e, g, prefab, point);
    true
}

/// `e` joins the registered, active group of `prefab` with room at whose free point `pos` stands, if that
/// point has a `spawnEffect`: that effect.
pub(super) fn adopt_with_effect(world: &mut World, e: Entity, prefab: u32, pos: crate::math::Vec3) -> Option<String> {
    let (g, point, effect) = world.get_resource::<SpawnGroups>()?.live.iter().enumerate().find_map(|(g, l)| {
        let open = l.def.registered && l.def.active && (l.spawned.len() as i32) < l.def.max_population;
        if !open || !l.def.prefabs.iter().any(|p| p.0 == Some(prefab)) {
            return None;
        }
        let i = standing_at(&l.def, pos, |i| !l.free[i])?;
        Some((g, i, l.def.points[i].effect.clone()?))
    })?;
    join(world, e, g, prefab, point);
    Some(effect)
}

/// The point of `def` that `pos` stands at: within a radial point's radius, else on the point
/// (a dropped one anywhere below it); `taken` points other than radial ones are skipped.
fn standing_at(def: &super::data::Group, pos: crate::math::Vec3, taken: impl Fn(usize) -> bool) -> Option<usize> {
    def.points.iter().enumerate().position(|(i, p)| {
        let (dx, dz, dy) = (pos.x - p.position.x, pos.z - p.position.z, pos.y - p.position.y);
        let flat = (dx * dx + dz * dz).sqrt();
        !(p.kind != PointKind::Radial && taken(i))
            && match p.kind {
                PointKind::Radial => flat <= p.radius + 0.01,
                _ if p.drop_to_ground => flat <= 0.05 && (-20.5..=0.3).contains(&dy),
                _ => flat <= 0.05 && dy.abs() <= 0.05,
            }
    })
}

fn join(world: &mut World, e: Entity, g: usize, prefab: u32, point: usize) {
    world.entity_mut(e).insert(Instance { group: g, point });
    let mut s = world.resource_mut::<SpawnGroups>();
    if s.live[g].def.points[point].kind != PointKind::Radial {
        s.live[g].free[point] = false;
    }
    s.live[g].spawned.push((e, prefab));
}
