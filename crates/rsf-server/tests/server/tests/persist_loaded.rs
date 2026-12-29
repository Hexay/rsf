//! What `BasePlayer.Load`'s StartSleeping and the `PostServerLoad`s do to a save's sleepers and boats: a sleeper keeps
//! its tilt, falls when nothing holds it, is put off its seat; a boat's `boatSpawnTime` is the load's.

use std::time::Duration;

use super::boat_aboard::finished;
use super::persist_aboard::{Asleep, Record, asleep, at, parent_uid, pos_of, record, saved, started, uid};
use crate::entity::Transform;
use crate::entity::player::{Player, flags};
use crate::entity::saved::loaded_euler;
use crate::math::Vec3;
use crate::world::sav::SavFile;

/// `ServerFall`'s first run (`fallTickRate` 0.1 s) with nothing in reach; `started` runs one frame.
pub(super) const FIRST_FALL: f32 = 9.81 * 2.5 * 0.5 * 0.1 * 0.1;

/// `a`'s save with its boat gone and the player on its own.
fn alone(a: &Asleep, change: impl FnOnce(&mut Record)) -> SavFile {
    let mut sav = saved(a.h.sim.world());
    sav.entities.retain(|r| uid(r) != a.boat && (uid(r) == a.player || parent_uid(r) != Some(a.boat)));
    let r = sav.entities.iter_mut().find(|r| uid(r) == a.player).unwrap();
    r.parent = None;
    change(r);
    sav
}

#[test]
fn a_sleeper_without_a_parent_keeps_its_tilt() {
    let a = asleep();
    let tilt = Vec3::new(358.266, 359.919, 359.017);
    let sav = alone(&a, |r| r.base_entity.as_deref_mut().unwrap().rot = tilt.proto());
    let again = saved(started(sav).sim.world());
    let rot = Vec3::from_proto(&record(&again, a.player).base_entity.as_deref().unwrap().rot);
    assert_eq!(rot, loaded_euler(tilt), "BaseEntity.Load: localRotation = Quaternion.Euler(rot)");
}

#[test]
fn a_loaded_sleeper_with_nothing_under_it_falls() {
    let a = asleep();
    let sav = alone(&a, |r| r.base_entity.as_deref_mut().unwrap().pos.y += 6.0);
    let from = pos_of(record(&sav, a.player));
    let mut h = started(sav);
    let e = at(h.sim.world(), a.player);
    assert!(h.sim.world().get::<Player>(e).unwrap().has(flags::SERVER_FALL), "StartSleeping: SetServerFall(true)");
    for _ in 0..50 {
        h.advance(Duration::from_millis(100));
    }
    let w = h.sim.world();
    assert!(!w.get::<Player>(e).unwrap().has(flags::SERVER_FALL), "landed");
    let y = w.get::<Transform>(e).unwrap().position.y;
    assert!(y < from.y, "ServerFall: {y} from {}", from.y);
}

#[test]
fn a_player_saved_at_the_wheel_is_put_off_it() {
    let mut a = finished();
    let w = a.b.h.sim.world_mut();
    let wheel_at = crate::entity::bounds::position(w, a.wheel).unwrap();
    crate::vehicle::mount::mount_player(w, a.player, a.wheel, wheel_at.into());
    let (player, wheel) = (crate::deployable::ctx::net_id(w, a.player), crate::deployable::ctx::net_id(w, a.wheel));
    let sav = saved(w);
    let r = record(&sav, player);
    assert_eq!(r.base_player.as_deref().unwrap().mounted.0, wheel, "saved seated");

    let h = started(sav);
    let w = h.sim.world();
    let (e, seat) = (at(w, player), at(w, wheel));
    assert_eq!(crate::vehicle::mount::mounted_on(w, seat), None, "HandleMountedOnLoad: DismountPlayer");
    assert_ne!(crate::parent::uid(w, e), wheel, "SetParent(null)");
    let p = w.get::<Player>(e).unwrap();
    assert!(p.has(flags::SLEEPING) && p.lifestate == crate::entity::player::life::ALIVE);
    let (at_wheel, turn) = crate::entity::bounds::world_frame(w, seat);
    let want = at_wheel + turn.rotate(rsf_physics::v3(2.0, 0.2 - FIRST_FALL, 0.0));
    let got = rsf_physics::Vec3::from(w.get::<Transform>(e).unwrap().position);
    assert!((got - want).length() < 0.001, "GetDismountPosition: {got:?} {want:?}");
}

#[test]
fn a_loaded_boat_was_spawned_at_the_load() {
    let a = asleep();
    let h = started(saved(a.h.sim.world()));
    let w = h.sim.world();
    let spawned = w.get::<crate::vehicle::Vehicle>(at(w, a.boat)).unwrap().boat_spawn_time;
    assert_eq!(spawned, Some(crate::determinism::start::time(w)), "PlayerBoat.PostServerLoad: Init");
}
