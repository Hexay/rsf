//! What a save's sleepers and boats are after a disk load (`BasePlayer.Load`, `PostServerLoad`).

use super::persist_aboard::{Asleep, Record, asleep, parent_uid, record, saved, started, uid};
use crate::entity::saved::loaded_euler;
use crate::math::Vec3;
use crate::world::sav::SavFile;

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
