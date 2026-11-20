//! `TrainCar.SpaceIsClear` over the real collider bake: a snapped workcart's own `Vehicle World`
//! colliders sit at its track pose (so "clear" is not "nothing registered"), and a second
//! workcart on the same spot is not clear; one with no track near is killed too.

use std::path::Path;

use crate::conn::auth::DevAuth;
use crate::entity::colliders::{EntityColliders, owner};
use crate::entity::invoke::{Invoke, due_at};
use crate::math::Vec3;
use crate::truth::trains::TrainTracks;
use crate::vehicle::engine::train_car::space_is_clear;
use crate::{ServerConfig, Sim};

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");
const WORKCART: &str = "assets/content/vehicles/trains/workcart/workcart.entity.prefab";
/// fix-vehicles35's staged dump (installed at its merge as truth `trains.1000.12345.json`).
const STAGED: &str = "truth-stage/veh35/trains.1000.12345.json";
/// npcw1's first workcart as vanilla snapped it (f2003 bits 42b30326,c232d70a,4318fffb).
const AT: Vec3 = Vec3::new(89.50615, -44.71, 152.99992);

fn boot() -> Sim {
    let out = Path::new(OUT);
    let mut c = ServerConfig::new(out.join("m2-26139947/proceduralmap.1000.12345.289.map"));
    c.truth = out.join("truth/26139947");
    c.colliders = Some(out.join("physics/26139947/colliders5.bin"));
    let (map, content, combat) = crate::runtime::load_world(&c).unwrap();
    let mut sim = Sim::new(c, map, Box::new(DevAuth::default()), content);
    let w = sim.world_mut();
    w.insert_resource(combat);
    if !w.contains_resource::<TrainTracks>() {
        let j = serde_json::from_str(&std::fs::read_to_string(out.join(STAGED)).unwrap()).unwrap();
        let t = TrainTracks::from_json(&j, |p| w.resource::<crate::truth::Prefabs>().id_of(p));
        w.insert_resource(t);
    }
    sim
}

/// `(layer, owner)` of every collider overlapping `e`'s world bounds on `mask`.
fn overlapping(w: &bevy_ecs::world::World, e: bevy_ecs::entity::Entity, mask: i32) -> Vec<(u8, u64)> {
    let b = crate::entity::bounds::world_bounds(w, e).unwrap();
    let obb = rsf_physics::Obb { center: b.position, rotation: b.rotation, half: b.extents };
    let phys = w.resource::<crate::physics::Physics>();
    let mut refs = Vec::new();
    phys.world.overlap(&rsf_physics::Volume::Box(obb), &rsf_physics::QueryFilter::mask(mask), &mut refs);
    refs.iter().filter_map(|&r| phys.world.describe(r)).collect()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/physics/26139947 and the staged trains dump"]
fn a_snapped_workcart_holds_its_space_and_blocks_a_second() {
    let mut sim = boot();
    let w = sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(WORKCART).unwrap();
    let vehicle_world = 1 << rsf_physics::layers::layer::VEHICLE_WORLD;
    // 6 m above the track: the snap must carry the colliders down (bounds are 4.25 m tall).
    let above = Vec3::new(AT.x, AT.y + 6.0, AT.z);
    let spawn = |w: &mut bevy_ecs::world::World| crate::entity::spawn::create_entity(w, prefab, above, Vec3::ZERO).unwrap();
    let a = spawn(w);
    let own = owner(w.get::<crate::entity::Networkable>(a).unwrap().id);
    assert!(w.get::<EntityColliders>(a).is_some_and(|c| !c.0.is_empty()));
    let hits = overlapping(w, a, vehicle_world);
    println!("first car: {} Vehicle World hits in its bounds, owners {:?}", hits.len(), hits.iter().map(|h| h.1).collect::<std::collections::BTreeSet<_>>());
    assert!(hits.iter().filter(|h| h.1 == own).count() >= 14, "its 14 baked Vehicle World parts follow the snap: {hits:?}");
    assert!(space_is_clear(w, a));
    assert!(due_at(w, a, Invoke::KillMessage).is_none());
    let b = spawn(w);
    assert!(!space_is_clear(w, b), "the first car's colliders are in the way");
    assert!(due_at(w, b, Invoke::KillMessage).is_some());
    let far = crate::entity::spawn::create_entity(w, prefab, Vec3::new(AT.x + 400.0, 40.0, AT.z), Vec3::ZERO).unwrap();
    assert!(due_at(w, far, Invoke::KillMessage).is_some(), "killofftracktrains");
}
