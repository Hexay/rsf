//! A wall's colliders are its skin's conditional models (`ConstructionSkin`): a lone wall on a
//! foundation takes the `full` variant at every grade, so it stops a ray and carries the model bit.

use std::time::Duration;

use rsf_net::{Packet, Payload, RpcMessage};
use rsf_physics::{QueryFilter, v3 as pv3};

use super::building::{aim_socket, builder, foundation, id_of, pose};
use super::building_fixture::*;
use super::building_harness::*;
use super::harness::packets;
use crate::building::Block;
use crate::building::geom::rot;
use crate::building::hammer::DO_UPGRADE_TO_GRADE;
use crate::entity::{NetId, NetIndex};

fn upgrade(b: &mut Builder, id: u64, grade: i32) -> Vec<Packet> {
    let mut args = grade.to_le_bytes().to_vec();
    args.extend(0u64.to_le_bytes());
    let rpc = RpcMessage { entity: id, name_id: DO_UPGRADE_TO_GRADE, args };
    let mut out = b.h.send(1, rpc.encode().unwrap());
    out.extend(b.h.advance(Duration::from_millis(200)));
    packets(&out, 1)
}

#[test]
fn a_wall_blocks_a_ray_at_every_grade() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 1000);
    b.give_main("stones", 1000);
    let f = foundation(&mut b);
    let (fp, fq) = pose(&f);
    let held = b.hold("building.planner");
    let m = aim_socket(&b, WALL, id_of(&f), "foundation/sockets/wall-female/1", fp, fq, pv3(0.0, 0.0, -1.5));
    let w = snapshot(&b.place(held, &m), WALL).expect("wall");
    let id = id_of(&w);
    let (wp, wq) = pose(&w);
    let probe = |b: &Builder| {
        let world = b.h.sim.world();
        let from = wp + rot(wq, pv3(0.0, 1.5, 3.0));
        let hit = world
            .resource::<crate::physics::Physics>()
            .world
            .raycast(from, rot(wq, pv3(0.0, 0.0, -1.0)), 6.0, &QueryFilter::mask(1 << 21));
        hit.map(|h| h.owner)
    };
    // The fixture's grades (skin_fixture::GRADES).
    for grade in 0..=2 {
        if grade > 0 {
            upgrade(&mut b, id, grade);
        }
        let world = b.h.sim.world();
        let e = world.resource::<NetIndex>().0[&NetId(id)];
        let block = *world.get::<Block>(e).unwrap();
        assert_eq!(block.grade, grade);
        assert!(block.model_state & 1 != 0, "grade {grade}: full variant off ({:#b})", block.model_state);
        assert_eq!(probe(&b), Some(id), "grade {grade}: the ray passed the wall");
    }
}
