//! The kept list of entities with a `WaterVolume` gives the volumes a walk over every entity gives, in its order.

use bevy_ecs::prelude::{Entity, World};

use super::persist_aboard::saved;
use super::seats_saved::{boot, entity, spawn};
use crate::entity::Networkable;
use crate::world::water_volumes::{collect, posed};

const POOLS: [&str; 2] = [
    "assets/prefabs/misc/summer_dlc/abovegroundpool/abovegroundpool.deployed.prefab",
    "assets/prefabs/misc/summer_dlc/paddling_pool/paddlingpool.deployed.prefab",
];
const SOFA: &str = "assets/bundled/prefabs/static/sofa.static.prefab";

/// How many volumes there are, the kept list's compared with the walk's.
fn volumes(w: &mut World, when: &str) -> usize {
    let all: Vec<Entity> = w.query::<(Entity, &Networkable)>().iter(w).map(|(e, _)| e).collect();
    let (kept, walked) = (collect(w), posed(w, &all));
    assert_eq!(format!("{kept:?}"), format!("{walked:?}"), "{when}");
    kept.len()
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn the_kept_water_volumes_are_those_of_a_walk() {
    let mut sim = boot(None);
    let w = sim.world_mut();
    let before = volumes(w, "a new world");
    // from east to west: net id order is not grid order
    let pools: Vec<u64> = (0u8..6).map(|i| spawn(w, POOLS[usize::from(i % 2)], 200.0 - f32::from(i) * 70.0)).collect();
    assert_eq!(volumes(w, "pools put down"), before + 6);
    spawn(w, SOFA, 0.0);
    assert_eq!(volumes(w, "an entity without water"), before + 6);
    for id in [pools[1], pools[4]] {
        crate::entity::kill::kill(w, entity(w, id));
    }
    assert_eq!(volumes(w, "two pools killed"), before + 4);
    spawn(w, POOLS[0], 10.0);
    assert_eq!(volumes(w, "another pool"), before + 5);
    let mut again = boot(Some(saved(sim.world())));
    let w = again.world_mut();
    assert_eq!(volumes(w, "loaded"), before + 5);
    crate::entity::kill::kill(w, entity(w, pools[0]));
    assert_eq!(volumes(w, "a loaded pool killed"), before + 4);
}
