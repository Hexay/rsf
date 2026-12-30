//! An entity nested in a prefab has its colliders in the PhysX scene once: they go with it.

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::Aabb;

use super::physx_player_boat::{FIXED, boot, one_scene};
use crate::entity::colliders::EntityColliders;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item_physics::physx::Scene;
use crate::math::Vec3;
use crate::physics::Physics;
use crate::truth::Prefabs;

/// The bounds of the solids that name `e`.
fn bounds(w: &mut World, e: Entity) -> Vec<Aabb> {
    let (phys, id) = (w.resource::<Physics>().clone(), w.get::<Networkable>(e).unwrap().id.0);
    let mut q = w.query::<&EntityColliders>();
    q.iter(w).flat_map(|c| c.0.iter().filter_map(|&h| phys.world.dynamic(h)).collect::<Vec<_>>()).filter(|c| c.owner == id).map(|c| c.geom.aabb()).collect()
}

/// The scene's statics in bounds `b`.
fn statics_at(w: &World, b: &Aabb) -> usize {
    let px = &w.non_send::<Scene>().world;
    let want = [b.min.x, b.min.y, b.min.z, b.max.x, b.max.y, b.max.z];
    let there = |i: &[f32; 22]| i[13..19].iter().zip(want).all(|(a, b)| (a - b).abs() < 0.02);
    (0..200_000).filter_map(|id| px.static_info(id)).filter(there).count()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_felled_palm_and_a_killed_sofa_leave_nothing_behind() {
    let lock = one_scene();
    let mut sim = boot();
    let w = sim.world_mut();
    let [island, site] = ["deepsea_island_tropical1.prefab", "/Desert_Dwelling_single_P.prefab"].map(|n| w.resource::<Prefabs>().iter().find(|i| i.path.ends_with(n)).map(|i| i.id).unwrap());
    let site = crate::entity::spawn::create_entity(w, site, Vec3::new(900.0, 300.0, -900.0), Vec3::ZERO).unwrap();
    crate::entity::spawn::create_entity(w, island, Vec3::new(-900.0, 300.0, -900.0), Vec3::ZERO).unwrap();
    let palms: Vec<u32> = w.resource::<Prefabs>().iter().filter(|i| i.path.contains("/palm_tree_tropical_med_a_entity")).map(|i| i.id).collect();
    let found = w.resource::<NetIndex>().0.iter().filter(|(_, e)| w.get::<Networkable>(**e).is_some_and(|n| palms.contains(&n.prefab_id)));
    let palm = found.min_by_key(|(id, _): &(&NetId, _)| id.0).map(|(_, &e)| e).unwrap();
    let (trunk, (sofa, seat)) =(bounds(w, palm)[0], crate::children::children_of(w, site).into_iter().find_map(|c| Some((c, *bounds(w, c).first()?))).unwrap());
    sim.step(FIXED, Vec::new());
    let before = (statics_at(sim.world(), &trunk), statics_at(sim.world(), &seat));
    let w = sim.world_mut();
    crate::entity::kill::kill(w, palm);
    crate::entity::kill::kill(w, sofa);
    sim.step(FIXED * 2, Vec::new());
    let left = |e| sim.world().get_entity(e).is_ok();
    assert_eq!([left(palm), left(sofa), left(site)], [false, false, true]);
    let after = (statics_at(sim.world(), &trunk), statics_at(sim.world(), &seat));
    assert_eq!((before, after), ((1, 1), (0, 0)), "the palm's trunk and the sofa, before and after");
    drop(sim);
    drop(lock);
}
