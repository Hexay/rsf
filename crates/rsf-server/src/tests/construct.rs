//! ConstructableEntity.DoRepair (`combat::repair_construct`) on build 26139947's ballista
//! constructable (750 wood, 10 hits): 75 a hit, short stacks take what is there, an empty
//! inventory fails, the last hit replaces it with the ballista, owner kept.

use std::path::Path;
use std::time::Duration;

use bevy_ecs::entity::Entity;

use super::damage_fixture::player;
use super::harness::Harness;
use crate::combat::repair_construct::Construction;
use crate::entity::{NetIndex, Networkable};
use crate::guns::ammo::give_to_inventory;
use crate::math::Vec3;
use crate::truth::{ItemDefinitions, Prefabs};

const CONSTRUCTABLE: &str = "assets/content/vehicles/siegeweapons/ballista/ballista.constructable.entity.prefab";
const BALLISTA: &str = "assets/content/vehicles/siegeweapons/ballista/ballista.entity.prefab";

fn wood(h: &Harness, p: Entity, id: i32) -> i32 {
    crate::building::pay::get_amount(h.sim.world(), p, id)
}

#[test]
fn hammer_hits_build_a_ballista() {
    let truth = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/truth/26139947");
    if !truth.join("entities.json").is_file() {
        return eprintln!("skipped: no {}", truth.display());
    }
    let mut content = super::building_fixture::content(&[]);
    content.truth = crate::truth::load(&truth).unwrap();
    let mut h = Harness::with_content(|c| c.truth = truth, content);
    h.advance(Duration::from_millis(50));
    h.join(1, 7);
    let p = player(&h, 1);
    let w = h.sim.world_mut();
    let (Some(site), Some(ballista)) = (w.resource::<Prefabs>().id_of(CONSTRUCTABLE), w.resource::<Prefabs>().id_of(BALLISTA)) else {
        return eprintln!("skipped: no ballista prefabs in truth");
    };
    let id = w.resource::<ItemDefinitions>().by_name("wood").unwrap().itemid;
    let e = crate::entity::spawn::spawn_prefab(w, site, Vec3::new(40.0, 10.0, 0.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    crate::deployable::signs::access::set_owner(w, e, 7);
    give_to_inventory(w, p, id, 400);

    let placed = |h: &Harness| h.sim.world().get::<crate::entity::cast_noclip::TimePlaced>(e).map(|t| t.0);
    let spawned = placed(&h);
    let hit = |h: &mut Harness| {
        h.advance(Duration::from_millis(50));
        crate::combat::repair::do_repair(h.sim.world_mut(), p, e)
    };
    hit(&mut h);
    assert_eq!(h.sim.world().get::<Construction>(e).map(|c| c.0.clone()), Some(vec![75]));
    assert_eq!(wood(&h, p, id), 325);
    for _ in 0..5 {
        hit(&mut h);
    }
    hit(&mut h);
    assert_eq!(h.sim.world().get::<Construction>(e).map(|c| c.0.clone()), Some(vec![400]), "the last 25 of a short stack");
    assert!(placed(&h) > spawned, "UpdateState's stage change restamped timePlaced: {spawned:?} → {:?}", placed(&h));
    hit(&mut h);
    assert_eq!(h.sim.world().get::<Construction>(e).map(|c| c.0.clone()), Some(vec![400]), "no wood: nothing added");

    give_to_inventory(h.sim.world_mut(), p, id, 400);
    for _ in 0..5 {
        hit(&mut h);
    }
    assert_eq!(wood(&h, p, id), 50, "350 more finished it");
    let w = h.sim.world();
    assert!(w.get_entity(e).is_err() || w.get::<Networkable>(e).is_none(), "the constructable is killed");
    let built: Vec<Entity> = w.resource::<NetIndex>().0.values().copied().filter(|&b| w.get::<Networkable>(b).is_some_and(|n| n.prefab_id == ballista)).collect();
    assert_eq!(built.len(), 1, "one ballista spawned");
    assert_eq!(crate::deployable::signs::access::owner(w, built[0]), 7, "OwnerID carried over");
}
