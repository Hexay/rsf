//! A generator made by a fresh start saves its puzzle reset: without the list of what its groups had out, a load
//! spawns their crates a second time.

use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::ballista_fixture::content;
use super::harness::Harness;
use crate::entity::save::SaveInfo;
use crate::math::Vec3;
use crate::spawn_group::puzzle::{Dangling, Puzzle, PuzzleOf};
use crate::spawn_group::puzzle_tick::{Cfg, Timer};

#[test]
fn a_fresh_generators_reset_is_saved() {
    let mut prefab = 0;
    let c = content(|d| prefab = u32::try_from(d["entities"][0]["prefabID"].as_u64().unwrap()).unwrap());
    let mut h = Harness::with_content(|_| {}, c);
    let w = h.sim.world_mut();
    let e = crate::entity::spawn::create_prefab(w, prefab, Vec3::new(10.0, 5.0, 0.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    let cfg = Cfg { radius: 30.0, reset_world: vec![Vec3::new(12.0, 5.0, 1.0)], ..Default::default() };
    let sender = w.spawn((Puzzle(Vec::new()), Timer::new(cfg))).id();
    w.entity_mut(e).insert((PuzzleOf(sender), Dangling(vec![77])));
    let mut msg = ProtoEntity::default();
    let info = SaveInfo { for_connection: crate::net::ConnId(0), time: 0.0, frame: 0, for_disk: true, real: None };
    crate::persist::disk::finish(w, e, info, &mut msg);
    let p = msg.puzzle_reset.expect("no puzzleReset");
    assert_eq!(p.player_detection_radius, 30.0);
    assert_eq!(p.dangling_spawned_instances.iter().map(|i| i.0).collect::<Vec<_>>(), [77]);
    assert_eq!(p.reset_positions, [Vec3::new(2.0, 0.0, 1.0).proto()]);
}
