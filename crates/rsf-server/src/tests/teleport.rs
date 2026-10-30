//! Admin teleport commands (`conn::teleport`) and the AntiHack pause a dismount leaves.

use super::harness::{Harness, NET};
use crate::entity::Transform;
use crate::entity::groups::SubscriberIndex;
use crate::math::Vec3;
use crate::net::ConnId;

const ADMIN: u64 = 76_561_190_000_000_004;
const OTHER: u64 = 76_561_190_000_000_005;

fn player(h: &Harness, conn: u64) -> bevy_ecs::entity::Entity {
    h.sim.world().resource::<SubscriberIndex>().0[&ConnId(conn)]
}

fn position(h: &Harness, conn: u64) -> Vec3 {
    h.sim.world().get::<Transform>(player(h, conn)).map_or(Vec3::ZERO, |t| t.position)
}

fn cmd(s: &str) -> Vec<u8> {
    rsf_net::Payload::encode(&rsf_net::ConsoleCommandC2S(s.into())).unwrap()
}

/// Two awake players, conn 1 a moderator.
fn two() -> Harness {
    let mut h = Harness::with(|c| c.startup = vec![format!("moderatorid {ADMIN}")]);
    for (conn, user) in [(1, ADMIN), (2, OTHER)] {
        h.join(conn, user);
        for _ in 0..20 {
            h.advance(NET);
        }
        let at = position(&h, conn);
        h.wake(conn, at);
    }
    h.advance(NET);
    h
}

#[test]
fn teleport_commands_move_the_named_player() {
    let mut h = two();
    h.send(1, cmd("teleportpos 10,20,30"));
    assert_eq!(position(&h, 1), Vec3::new(10.0, 20.0, 30.0));
    h.send(1, cmd(&format!("teleport2me player{OTHER}")));
    assert_eq!(position(&h, 2), Vec3::new(10.0, 20.0, 30.0));
    h.send(2, cmd("teleportpos 50,60,70"));
    assert_eq!(position(&h, 2), Vec3::new(10.0, 20.0, 30.0), "not a moderator");
    h.send(1, cmd("teleportpos 1,2,3"));
    h.send(1, cmd(&format!("teleport player{OTHER}")));
    assert_eq!(position(&h, 1), Vec3::new(10.0, 20.0, 30.0));
}

#[test]
fn a_dismount_pauses_speed_and_tick_distance_checks() {
    let mut h = two();
    let e = player(&h, 1);
    crate::entity::antihack::on_dismount(h.sim.world_mut(), e);
    let ah = h.sim.world().get::<crate::entity::antihack::AntiHack>(e).unwrap();
    assert_eq!(ah.state.speed.pause_time, 5.0);
    assert_eq!(ah.state.player.tick_distance_pausetime, 5.0);
}
