//! An entity nested in a prefab (an engine's `fuel_storage`): vanilla's `Collider.ToBaseEntity` names it, and its colliders
//! stand once.

use std::fmt::Write as _;

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::library::Trs;
use rsf_physics::{Collider, v3};

use crate::children::templates::{Attach, ChildTemplates};
use crate::entity::colliders::EntityColliders;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::Vec3;
use crate::physics::Physics;
use crate::truth::Prefabs;

/// smallengine.deployed.
const ENGINE: u32 = 89_844_878;

fn solids(w: &mut World) -> Vec<(Entity, Collider)> {
    let phys = w.resource::<Physics>().clone();
    let mut q = w.query::<(Entity, &EntityColliders)>();
    q.iter(w).flat_map(|(e, c)| c.0.iter().filter_map(|&h| Some((e, phys.world.dynamic(h)?))).collect::<Vec<_>>()).collect()
}

fn path(w: &World, prefab: u32) -> String {
    let info = w.resource::<Prefabs>().get(prefab);
    info.map_or_else(|| prefab.to_string(), |i| i.path.rsplit('/').next().unwrap_or_default().to_owned())
}

fn name(w: &World, id: u64) -> String {
    let e = w.resource::<NetIndex>().0.get(&NetId(id)).copied();
    let prefab = e.and_then(|e| w.get::<Networkable>(e)).map(|n| n.prefab_id);
    prefab.map_or_else(|| format!("#{id}"), |p| path(w, p))
}

/// The names of `root`'s colliders, a line each.
fn names_under(w: &mut World, root: Entity) -> Vec<String> {
    let mut names: Vec<String> = solids(w).into_iter().filter(|(e, _)| *e == root).map(|(_, c)| name(w, c.owner)).collect();
    names.sort();
    names
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn an_engines_fuel_box_is_its_storages_until_that_dies() {
    let mut sim = super::player_water::boot_with(|_| {});
    let w = sim.world_mut();
    let engine = crate::entity::spawn::create_entity(w, ENGINE, Vec3::new(-900.0, 300.0, -900.0), Vec3::ZERO).unwrap();
    let both = names_under(w, engine);
    assert_eq!(both.iter().filter(|n| *n == "fuel_storage.prefab").count(), 1, "{both:?}");
    crate::entity::root_pose::assign_position(w, engine, v3(-890.0, 300.0, -900.0));
    assert_eq!(names_under(w, engine), both, "moved");
    let fuel = crate::children::children_of(w, engine)[0];
    crate::entity::kill::kill(w, fuel);
    let alone: Vec<String> = both.into_iter().filter(|n| n != "fuel_storage.prefab").collect();
    assert_eq!(names_under(w, engine), alone, "its storage killed");
}

/// Every prefab with a nested entity that has solid colliders, spawned: one line a nested GameObject into `RSF_NESTED_TABLE`.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn every_nested_collider_stands_once_and_names_its_own_entity() {
    let mut sim = super::player_water::boot_with(|_| {});
    let w = sim.world_mut();
    let lib = w.resource::<Physics>().library.clone();
    let mut prefabs: Vec<u32> = w.resource::<Prefabs>().iter().map(|i| i.id).filter(|&p| lib.has_nested(p)).collect();
    prefabs.sort_unstable_by_key(|&p| w.resource::<Prefabs>().get(p).map(|i| i.path.clone()));
    let (mut table, mut wrong, mut lost) = (String::new(), Vec::new(), Vec::new());
    for (k, prefab) in prefabs.into_iter().enumerate() {
        let defs = w.resource::<ChildTemplates>().get(prefab).unwrap_or_default();
        let own = |p: u32| lib.prefab(p).map_or(0, <[_]>::len);
        let nested: Vec<_> = defs.iter().filter(|d| d.embedded && own(d.prefab) > 0).collect();
        let before: Vec<Entity> = solids(w).into_iter().map(|(e, _)| e).collect();
        let at = Vec3::new(-1900.0 + 60.0 * (k % 60) as f32, 900.0, -1900.0 + 60.0 * (k / 60) as f32);
        let Some(root) = crate::entity::spawn::create_entity(w, prefab, at, Vec3::ZERO) else { continue };
        let all: Vec<_> = solids(w).into_iter().filter(|(e, _)| !before.contains(e)).collect();
        // a cargo ship's ServerInit puts it on the sea
        let stood = w.get::<crate::entity::Transform>(root).unwrap().position;
        let frame = Trs { position: stood.into(), rotation: rsf_physics::Quat::IDENTITY, scale: crate::entity::bounds::scale_of(w, root) };
        for n in lib.nested(prefab) {
            let stands = Trs::chain_pose(&n.chain).0;
            let child = nested.iter().map(|d| ((d.prefab_pos() - stands).length(), d)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|c| c.0 < 0.02);
            let (mut copies, mut names) = (Vec::new(), Vec::new());
            for &i in &n.parts {
                let Some(c) = lib.place_collider(&lib.prefab(prefab).unwrap()[i as usize], &frame, None, 0) else { continue };
                let near = |o: &Collider| {
                    let (a, b) = (o.geom.aabb(), c.geom.aabb());
                    o.layer == c.layer && (a.min - b.min).length() < 0.01 && (a.max - b.max).length() < 0.01
                };
                let hit: Vec<_> = all.iter().filter(|(_, o)| near(o)).collect();
                copies.push(hit.len());
                names.extend(hit.iter().map(|(_, o)| name(w, o.owner)));
            }
            names.sort();
            names.dedup();
            let extra = child.is_some_and(|(_, d)| matches!(d.attach, Attach::Loose) && own(d.prefab) < n.parts.len());
            if let Some((_, d)) = child.filter(|_| !extra && names.contains(&path(w, prefab))) {
                wrong.push(format!("{} {} at {stands:?}, {:?}: {copies:?} {names:?}", path(w, prefab), path(w, d.prefab), d.attach));
            }
            let moved = child.is_some_and(|(_, d)| (d.pos - stands).length() > 0.02);
            if copies.contains(&0) {
                let its = child.map_or(0, |(_, d)| all.iter().filter(|(_, o)| name(w, o.owner) == path(w, d.prefab)).count());
                // TODO(exact): nested_colliders.rs's module doc: its overridden box
                let known = child.is_some_and(|(_, d)| path(w, prefab) == "deepsea_floatingcity4.prefab" && path(w, d.prefab) == "DoorManipulator.prefab");
                // ServerInit lifts a boat building station onto the water, two of its ten colliders off
                if !(known || moved && its > 0) {
                    lost.push(format!("{} {:?} at {stands:?}: {copies:?}", path(w, prefab), child.map(|(_, d)| path(w, d.prefab))));
                }
            }
            let child = child.map_or("-\t-\t0".into(), |(_, d)| format!("{}\t{}\t{}", path(w, d.prefab), if matches!(d.attach, Attach::Loose) { "loose" } else { "child" }, own(d.prefab)));
            writeln!(table, "{}\t{child}\t{}\t{copies:?}\t{names:?}", path(w, prefab), n.parts.len()).unwrap();
        }
        crate::entity::kill::kill(w, root);
    }
    if let Ok(out) = std::env::var("RSF_NESTED_TABLE") {
        std::fs::write(out, &table).unwrap();
    }
    assert!(wrong.is_empty(), "{} nested GameObjects whose colliders name the root:\n{}", wrong.len(), wrong.join("\n"));
    assert!(lost.is_empty(), "{} nested GameObjects without a collider in their place:\n{}", lost.len(), lost.join("\n"));
}

/// The bundle's islands set `skipDecorComponents` on their trees: a trumpet tree (`DecorScale` 1.1 to 1.5) has the scale it was
/// placed with, 0.8 to 1.3.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn an_islands_trees_keep_their_placed_scale() {
    let mut sim = super::player_water::boot_with(|_| {});
    let w = sim.world_mut();
    let island = w.resource::<Prefabs>().iter().find(|i| i.path.ends_with("deepsea_island_tropical2.prefab")).map(|i| i.id).unwrap();
    crate::entity::spawn::create_entity(w, island, Vec3::new(-900.0, 300.0, -900.0), Vec3::ZERO).unwrap();
    let mut q = w.query::<(Entity, &Networkable)>();
    let trees: Vec<Entity> = q.iter(w).filter(|(_, n)| path(w, n.prefab_id).starts_with("trumpet_tree")).map(|(e, _)| e).collect();
    let mut scales: Vec<f32> = trees.iter().map(|&t| (crate::entity::bounds::scale_of(w, t).y * 100.0).round() / 100.0).collect();
    scales.sort_by(f32::total_cmp);
    let placed: Vec<f32> = [vec![0.8; 4], vec![0.9; 8], vec![0.95; 2], vec![1.0; 46]].concat();
    assert_eq!(scales, placed);
}
