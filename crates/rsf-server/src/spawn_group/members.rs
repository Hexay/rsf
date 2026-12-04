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
            let at = def.points.iter().enumerate().position(|(i, p)| {
                let (dx, dz, dy) = (pos.x - p.position.x, pos.z - p.position.z, pos.y - p.position.y);
                let flat = (dx * dx + dz * dz).sqrt();
                let taken = p.kind != PointKind::Radial && found.iter().any(|&(_, _, q)| q == i);
                !taken
                    && match p.kind {
                        PointKind::Radial => flat <= p.radius + 0.01,
                        _ if p.drop_to_ground => flat <= 0.05 && (-20.5..=0.3).contains(&dy),
                        _ => flat <= 0.05 && dy.abs() <= 0.05,
                    }
            });
            if let Some(i) = at {
                found.push((e, prefab, i));
            }
        }
        if !found.is_empty() {
            tracing::debug!("spawn group {}: {} window members adopted", def.place, found.len());
        }
        for &(e, prefab, point) in &found {
            world.entity_mut(e).insert(Instance { group: g, point });
            let mut s = world.resource_mut::<SpawnGroups>();
            if s.live[g].def.points[point].kind != PointKind::Radial {
                s.live[g].free[point] = false;
            }
            s.live[g].spawned.push((e, prefab));
        }
    }
}
