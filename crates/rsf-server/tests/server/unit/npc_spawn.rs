use bevy_ecs::prelude::*;
use rsf_server::combat::hurt::Combat;
use rsf_server::entity::{NetId, Networkable, Transform};
use rsf_server::math::Vec3;
use rsf_server::npc::Npc;
use rsf_server::npc::spawn::*;
use crate::entity::colliders::{EntityColliders, PlayerShape};
use crate::persist::save_list::SaveList;
use crate::truth::{PrefabInfo, Prefabs};

#[test]
fn a_spawned_npc_is_an_npc_with_a_standing_capsule_and_never_saves() {
    let mut world = World::new();
    world.insert_resource(crate::physics::Physics::empty());
    world.init_resource::<SaveList>();
    let chain = ["ScientistNPC", "HumanNPC", "NPCPlayer", "BasePlayer"].map(String::from).to_vec();
    world.insert_resource(Prefabs::new([PrefabInfo { id: 7, chain, start_health: Some(150.0), ..Default::default() }]));
    let net = Networkable { id: NetId(40), prefab_id: 7, group: None, creation_frame: 0 };
    let tf = Transform { position: Vec3::new(1.0, 2.0, 3.0), rotation: Vec3::ZERO };
    let e = world.spawn((net, tf)).id();
    spawned(&mut world, e);
    assert!(world.get::<Npc>(e).is_some());
    assert!(world.get::<Combat>(e).is_some_and(|c| c.health == 150.0 && !c.dead));
    assert_eq!(world.get::<EntityColliders>(e).map(|c| c.0.len()), Some(1));
    assert_eq!(world.get::<PlayerShape>(e), Some(&PlayerShape::Standing));
    assert!(!world.resource::<SaveList>().contains(e), "HumanNPC never reaches persist::disk");
    spawned(&mut world, e);
    assert_eq!(world.get::<EntityColliders>(e).map(|c| c.0.len()), Some(1), "one capsule");
}
