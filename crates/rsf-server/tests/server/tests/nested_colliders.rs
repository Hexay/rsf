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
    let (mut table, mut wrong) = (String::new(), 0);
    for (k, prefab) in prefabs.into_iter().enumerate() {
        let defs = w.resource::<ChildTemplates>().get(prefab).unwrap_or_default();
        let own = |p: u32| lib.prefab(p).map_or(0, <[_]>::len);
        let nested: Vec<_> = defs.iter().filter(|d| d.embedded && own(d.prefab) > 0).collect();
        let before: Vec<Entity> = solids(w).into_iter().map(|(e, _)| e).collect();
        let at = Vec3::new(-1900.0 + 60.0 * (k % 60) as f32, 900.0, -1900.0 + 60.0 * (k / 60) as f32);
        let Some(root) = crate::entity::spawn::create_entity(w, prefab, at, Vec3::ZERO) else { continue };
        let all: Vec<_> = solids(w).into_iter().filter(|(e, _)| !before.contains(e)).collect();
        let frame = Trs { position: at.into(), rotation: rsf_physics::Quat::IDENTITY, scale: crate::entity::bounds::scale_of(w, root) };
        for n in lib.nested(prefab) {
            let stands = Trs::chain_pose(&n.chain).0;
            let child = nested.iter().map(|d| ((d.pos - stands).length(), d)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|c| c.0 < 0.02);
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
            wrong += usize::from(child.is_some() && names.contains(&path(w, prefab)));
            let child = child.map_or("-\t-\t0".into(), |(_, d)| format!("{}\t{}\t{}", path(w, d.prefab), if matches!(d.attach, Attach::Loose) { "loose" } else { "child" }, own(d.prefab)));
            writeln!(table, "{}\t{child}\t{}\t{copies:?}\t{names:?}", path(w, prefab), n.parts.len()).unwrap();
        }
        crate::entity::kill::kill(w, root);
    }
    if let Ok(out) = std::env::var("RSF_NESTED_TABLE") {
        std::fs::write(out, &table).unwrap();
    }
    assert_eq!(wrong, 0, "nested GameObjects whose colliders name the root (RSF_NESTED_TABLE)");
}
