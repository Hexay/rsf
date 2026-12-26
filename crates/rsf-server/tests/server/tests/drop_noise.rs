//! `GetDropVelocity`'s `Vector3Ex.Range(-0.5, 0.5)` on a lockstep stream (`rand::shared`).

use super::gather::player;
use super::harness::A_ID;
use crate::entity::{NetId, NetIndex};
use crate::item_physics::velocity::{item_cmd_drop, player_drop};
use crate::rand::shared::Shared;

#[test]
fn a_drop_draws_its_noise_from_the_lockstep_stream() {
    let mut p = player();
    let w = p.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(A_ID)];
    let mean = [item_cmd_drop(w, e, 0.0), player_drop(w, e)];
    w.insert_resource(Shared::new(5, 0, Vec::new()));
    let got = [item_cmd_drop(w, e, 0.0), player_drop(w, e)];
    w.insert_resource(Shared::new(5, 0, Vec::new()));
    let want = mean.map(|m| {
        let [x, y, z] = crate::rand::vector3_range(w, "test", -0.5, 0.5);
        m + rsf_physics::v3(x, y, z)
    });
    assert_eq!(got, want);
}
