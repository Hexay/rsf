//! BallistaGun.Load on the harness: each gun type's round, reload progress and aim survive our
//! save and a restart (the same `entity::saved` load a vanilla `.sav` takes), and a second save
//! writes the first's `ballistaGun`; `Magazine.Load` drops an ammo item it does not know.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};
use rsf_proto::generated::protobuf::BallistaGun as ProtoGun;

use super::ballista_fixture::*;
use super::persist::restart;
use crate::base::flags::{self, RESERVED5};
use crate::entity::save::{SaveInfo, save};
use crate::entity::{NetId, NetIndex};
use crate::math::unity::{self as u, FORWARD};
use crate::vehicle::ballista::{Gun, Magazine, ammo};

fn dir(pitch: f32, yaw: f32) -> PVec3 {
    u::rotate(u::euler(v3(pitch, yaw, 0.0)), FORWARD)
}

fn saved_gun(w: &World, e: Entity) -> Option<Box<ProtoGun>> {
    save(w, e, SaveInfo::disk(0.0, 0)).unwrap().ballista_gun
}

/// `b`'s world saved and restarted; the gun in it.
fn reloaded(b: &Bal, kind: Option<&str>) -> (super::harness::Harness, Entity) {
    let h = restart(b.h.sim.world(), content(|d| as_kind(kind, d)));
    let e = h.sim.world().resource::<NetIndex>().0[&NetId(b.gun_id)];
    (h, e)
}

#[test]
fn each_gun_type_keeps_its_round_reload_and_aim_through_a_restart() {
    for kind in [None, Some("Cannon"), Some("Mortar")] {
        let mut b = gun(kind, |_| {});
        ammo::admin_reload(b.h.sim.world_mut(), b.gun, 1);
        let aim = dir(-10.0, 25.0);
        b.set_aim(aim);
        let before = saved_gun(b.h.sim.world(), b.gun).expect("ballistaGun");
        let (h, e) = reloaded(&b, kind);
        let w = h.sim.world();
        let g = w.get::<Gun>(e).unwrap();
        assert_eq!(g.magazine, Magazine { capacity: 1, contents: 1, ammo_type: HAMMERHEAD }, "{kind:?}");
        assert_eq!((g.reload_progress, g.aim_dir), (1.0, aim), "{kind:?}");
        assert!(flags::has(w, e, RESERVED5), "{kind:?}: loaded flag");
        assert_eq!(saved_gun(w, e), Some(before), "{kind:?}: resaved as saved");
    }
}

#[test]
fn a_mid_reload_gun_keeps_its_progress_and_drops_an_unknown_round() {
    let mut b = gun(None, |_| {});
    {
        let mut g = b.h.sim.world_mut().get_mut::<Gun>(b.gun).unwrap();
        g.reload_progress = 0.3;
        g.magazine = Magazine { capacity: 1, contents: 1, ammo_type: 12_345 };
    }
    let (h, e) = reloaded(&b, None);
    let w = h.sim.world();
    let g = w.get::<Gun>(e).unwrap();
    assert_eq!(g.reload_progress, 0.3);
    assert_eq!(g.magazine.ammo_type, 0, "FindItemDefinition: none");
    let m = saved_gun(w, e).unwrap().magazine.unwrap();
    assert_eq!((m.capacity, m.contents, m.ammo_type), (1, 0, 0), "Magazine.Save without an ammo type");
}
