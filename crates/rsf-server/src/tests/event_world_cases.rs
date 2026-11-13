//! The events world checks (`event_world::world_check`), one per captured scenario; each run's
//! default capture under out/, overridden by its env var. `task events:world`.

use super::event_world::{OUT, world_check};

fn check(var: &str, default: &str) {
    world_check(&std::env::var(var).unwrap_or_else(|_| format!("{OUT}/{default}")));
}

#[test]
#[ignore = "needs out/truth/26139947, the m2 map + colliders and a vanilla airdrop run"]
fn airdrop_matches_vanilla() {
    check("RSF_EV_WORLD", "vectors/airdrop/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli run"]
fn patrolheli_matches_vanilla() {
    check("RSF_HELI_WORLD", "heli/cap3/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli-guns run"]
fn patrolheli_guns_matches_vanilla() {
    check("RSF_HELI_GUNS", "heli/guns1/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli-strafe run"]
fn patrolheli_strafe_matches_vanilla() {
    check("RSF_HELI_STRAFE", "heli/strafe2/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ heli.json), the m2 map + colliders and a vanilla patrolheli-flee run"]
fn patrolheli_flee_matches_vanilla() {
    check("RSF_HELI_FLEE", "heli/flee2/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ cargo.json, or RSF_CARGO_JSON), the m2 map + colliders and a vanilla cargoship run"]
fn cargoship_matches_vanilla() {
    check("RSF_CARGO_WORLD", "events8/cargo1/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ ch47.json, or RSF_CH47_JSON), the m2 map + colliders and a vanilla ch47 run"]
fn ch47_matches_vanilla() {
    check("RSF_CH47_WORLD", "events9/ch47a/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ bradley.json), the m2 map + colliders and a vanilla bradley run"]
fn bradley_matches_vanilla() {
    check("RSF_BRADLEY_WORLD", "events11/bradley1/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ bradley.json), the m2 map + colliders and a vanilla bradley-guns run"]
fn bradley_guns_matches_vanilla() {
    check("RSF_BRADLEY_GUNS", "events11/guns2/server.log");
}

#[test]
#[ignore = "needs out/truth/26139947 (+ bradley.json), the m2 map + colliders and a vanilla bradley-road run"]
fn bradley_road_matches_vanilla() {
    check("RSF_BRADLEY_ROAD", "events12/road1/server.log");
}
