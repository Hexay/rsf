//! Regressions for what tools/fuzz found (docs/server/FUZZ.md): each is the minimized case's
//! packets on the synthetic world.

use std::time::Duration;

use super::harness::{Harness, NET, kicked, tick};
use crate::entity::Transform;
use crate::entity::groups::SubscriberIndex;
use crate::math::Vec3;
use crate::net::ConnId;

const USER: u64 = 76_561_190_000_000_004;

/// Joined, loaded and awake at the spawn point; returns the tick stream.
fn awake(h: &mut Harness) -> rsf_net::TickStream {
    h.join(1, USER);
    for _ in 0..20 {
        h.advance(NET);
    }
    let e = h.sim.world().resource::<SubscriberIndex>().0[&ConnId(1)];
    let at = h.sim.world().get::<Transform>(e).map(|t| t.position).unwrap_or(Vec3::ZERO);
    let (s, _) = h.wake(1, at);
    h.advance(NET);
    s
}

fn position(h: &Harness) -> Option<Vec3> {
    let e = h.sim.world().resource::<SubscriberIndex>().0[&ConnId(1)];
    h.sim.world().get::<Transform>(e).map(|t| t.position)
}

/// fuzz `invariant-non-finite-transform-baseplayer`: teleportpos took "NaN" (ToVector3 parses
/// through decimal, which has none).
#[test]
fn teleportpos_never_makes_a_non_finite_position() {
    let mut h = Harness::with(|c| c.startup = vec![format!("moderatorid {USER}")]);
    awake(&mut h);
    let cmd = |s: &str| rsf_net::Payload::encode(&rsf_net::ConsoleCommandC2S(s.into())).unwrap();
    h.send(1, cmd("global.teleportpos 1e38,1e38,1e38 NaN,NaN,NaN 0"));
    assert_eq!(position(&h), Some(Vec3::ZERO));
    h.send(1, cmd("teleportpos \"10, 20, 30\""));
    assert_eq!(position(&h), Some(Vec3::new(10.0, 20.0, 30.0)));
}

/// fuzz `panic-entity-visibility-rs-116`: an admin (AntiHack ignores admins) ticked to y = 1e30,
/// whose network group overflowed the dungeon layer index.
#[test]
fn a_tick_far_above_the_dungeon_layers_does_not_overflow() {
    let mut h = Harness::with(|c| c.startup = vec![format!("moderatorid {USER}")]);
    let mut s = awake(&mut h);
    let out = h.send(1, tick(&mut s, Vec3::new(0.0, 1e30, -1e30), Vec3::ZERO));
    assert_eq!(kicked(&out, 1), None);
    for _ in 0..50 {
        h.advance(Duration::from_millis(100));
    }
    assert_eq!(position(&h).map(|p| p.y), Some(1e30));
}

/// hunt-15 s38: dying out of bounds at y = 1e30, vanilla's corpse Spawn throws (OnDied stops
/// there), and so does every RespawnAt's `SetParent(null)` after: the player stays dead.
#[test]
fn an_invalid_position_death_where_groups_throw_never_respawns() {
    let mut h = Harness::with(|c| c.startup = vec![format!("moderatorid {USER}")]);
    let mut s = awake(&mut h);
    h.send(1, tick(&mut s, Vec3::new(-3.4e38, 1e30, 1e-45), Vec3::ZERO));
    let lifestate = |h: &Harness| {
        let e = h.sim.world().resource::<SubscriberIndex>().0[&ConnId(1)];
        h.sim.world().get::<crate::entity::player::Player>(e).map(|p| p.lifestate)
    };
    for _ in 0..10 {
        h.advance(Duration::from_millis(100));
    }
    assert_eq!(lifestate(&h), Some(crate::entity::player::life::DEAD));
    let cmd = |s: &str| rsf_net::Payload::encode(&rsf_net::ConsoleCommandC2S(s.into())).unwrap();
    for _ in 0..2 {
        h.send(1, cmd("respawn"));
        for _ in 0..60 {
            h.advance(Duration::from_millis(100));
        }
        assert_eq!(lifestate(&h), Some(crate::entity::player::life::DEAD));
    }
}
