//! `VineSwingingTreeStump` (`vehicle::vine::stump`): a killed vine tree leaves one, and it grows the tree again.

use std::sync::Arc;

use bevy_ecs::entity::Entity;
use rsf_physics::library::{Part, PartShape};
use rsf_physics::{Collider, Geom, PhysicsWorld, Quat, v3};
use rsf_proto::generated::protobuf::TreeRespawn;

use super::vine_swing::{Jungle, PAIR, STUMP, TREE};
use crate::entity::save::{SaveInfo, save};
use crate::entity::saved::Restored;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::physics::Physics;

fn of(j: &mut Jungle, prefab: u32) -> Vec<Entity> {
    let w = j.h.sim.world_mut();
    w.query::<(Entity, &Networkable)>().iter(w).filter(|(_, n)| n.prefab_id == prefab).map(|(e, _)| e).collect()
}

fn fell(j: &mut Jungle) -> Entity {
    let far = j.trees[1];
    crate::entity::kill::kill(j.h.sim.world_mut(), far);
    let stumps = of(j, STUMP);
    assert_eq!(stumps.len(), 1, "DoServerDestroy leaves a stump");
    stumps[0]
}

fn saved(j: &Jungle, e: Entity, info: SaveInfo) -> Option<TreeRespawn> {
    save(j.h.sim.world(), e, info).unwrap().tree_respawn.map(|t| *t)
}

const PLAYER: u8 = 17;
const TREES: u8 = 30;

/// A collider of `layer` and `owner` 1.5 m beside each point, and the stump's `PreventBuildingVolume`: a 2 m capsule.
fn colliders(j: &mut Jungle, all: &[(Vec3, u8, u64)]) {
    let one = |&(at, layer, owner): &(Vec3, u8, u64)| Collider {
        geom: Geom::Box(rsf_physics::Obb { center: v3(at.x + 1.5, at.y + 1.0, at.z), rotation: Quat::IDENTITY, half: v3(0.3, 0.9, 0.3) }),
        layer,
        owner,
        px: None,
    };
    let mut phys = Physics { world: Arc::new(PhysicsWorld::new(None, all.iter().map(one).collect())), ..Physics::empty() };
    let volume = PartShape::Capsule { center: v3(0.0, 1.0, 0.0), radius: 2.0, height: 6.0, direction: 1 };
    let part = Part { layer: 29, exclude_layers: 0, chain: Vec::new(), shape: volume };
    let mut library = rsf_physics::library::ColliderLibrary::default();
    library.set_prevent(STUMP, vec![(part, String::new())]);
    phys.library = Arc::new(library);
    j.h.sim.world_mut().insert_resource(phys);
}

#[test]
fn a_killed_tree_grows_again_from_its_stump() {
    let mut j = Jungle::new(&PAIR);
    let at = j.h.sim.world().get::<Transform>(j.trees[1]).unwrap().position;
    let stump = fell(&mut j);
    assert_eq!(j.h.sim.world().get::<Transform>(stump).unwrap().position, at);
    let near = j.trees[0];
    let w = j.h.sim.world();
    let owner = w.get::<Networkable>(near).unwrap().id.0;
    let beside = w.get::<Transform>(near).unwrap().position;
    colliders(&mut j, &[(beside, TREES, owner)]);
    j.run(2.5);
    assert_eq!((of(&mut j, STUMP).len(), of(&mut j, TREE).len(), j.vines().len()), (1, 1, 0), "MinTreeRespawnTime is 3 s here");
    j.run(1.0);
    assert_eq!((of(&mut j, STUMP).len(), of(&mut j, TREE).len()), (0, 2));
    assert_eq!(j.vines().len(), 2, "NotifyNearbyTreesSpawned hangs the other tree's vine again");
}

#[test]
fn a_player_in_the_way_holds_the_tree_back_ten_seconds() {
    let mut j = Jungle::new(&PAIR);
    let stump = fell(&mut j);
    let at = j.h.sim.world().get::<Transform>(stump).unwrap().position;
    colliders(&mut j, &[(at, PLAYER, 0)]);
    j.run(3.5);
    assert_eq!(of(&mut j, TREE).len(), 1);
    colliders(&mut j, &[]);
    j.run(8.0);
    assert_eq!(of(&mut j, TREE).len(), 1, "it asks again 10 s later");
    j.run(2.5);
    assert_eq!((of(&mut j, STUMP).len(), of(&mut j, TREE).len()), (0, 2));
}

#[test]
fn a_stumps_time_goes_to_the_save_and_back() {
    let mut j = Jungle::new(&PAIR);
    let stump = fell(&mut j);
    j.run(1.0);
    let w = j.h.sim.world();
    let t = w.resource::<crate::sim::SimTime>();
    let disk = SaveInfo::disk(t.seconds(), t.frame);
    let was = saved(&j, stump, disk).unwrap();
    assert!((was.time_to_respawn - 2.0).abs() < 0.05 && was.tree_index == 1, "{was:?}");
    assert!(saved(&j, stump, SaveInfo { for_disk: false, ..disk }).is_none(), "disk only");

    let whole = save(j.h.sim.world(), stump, disk).unwrap();
    let w = j.h.sim.world_mut();
    let at = *w.get::<Transform>(stump).unwrap();
    crate::entity::kill::kill(w, stump);
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let e = crate::entity::spawn::create_prefab_with(w, None, STUMP, at.position, at.rotation, one, ()).unwrap();
    w.entity_mut(e).insert(Restored(whole));
    crate::lifecycle::server_init(w, e);
    j.run(1.5);
    assert_eq!(of(&mut j, TREE).len(), 1);
    j.run(1.0);
    assert_eq!((of(&mut j, STUMP).len(), of(&mut j, TREE).len()), (0, 2));
}
