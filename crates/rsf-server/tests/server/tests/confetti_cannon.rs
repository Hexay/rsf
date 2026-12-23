//! `ConfettiCannon` on a wooden box retyped as one: the blast's timers, its damage, what lights it.

use serde_json::json;

use super::base_fixture::*;
use super::base_harness::*;
use super::building_harness::*;
use super::loot_refused::typed_box;
use super::privilege::entity;
use crate::base::flags::{self, BUSY, ON_FIRE};
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Combat;
use crate::truth::Prefabs;
use crate::truth::base_fields::BaseFields;

const BLAST: u32 = 2_995_985_310;

fn cannon() -> (Builder, u64) {
    let (mut b, id) = typed_box(&["ConfettiCannon"]);
    let mut prefabs = b.h.sim.world_mut().resource_mut::<Prefabs>();
    let p = prefabs.get_mut(WOODBOX).unwrap();
    p.fields.base = BaseFields::parse(&json!({"InitialBlastDelay": 1.0, "BlastCooldown": 5.0, "DamagePerBlast": 3.0}), &p.chain);
    (b, id)
}

fn lit(b: &Builder, id: u64) -> (bool, bool) {
    let f = world_flags(b, id);
    (f & BUSY != 0, f & ON_FIRE != 0)
}

fn health(b: &Builder, id: u64) -> f32 {
    b.h.sim.world().get::<Combat>(entity(b, id).unwrap()).unwrap().health
}

fn wait(b: &mut Builder, tenths: u32) {
    for _ in 0..tenths {
        advance(b, 100);
    }
}

#[test]
fn a_blast_burns_a_second_hurts_the_cannon_and_cools_down_for_five() {
    let (mut b, id) = cannon();
    let full = health(&b, id);
    rpc(&mut b, id, BLAST, Vec::new());
    assert_eq!(lit(&b, id), (true, true));
    assert_eq!(health(&b, id), full);
    wait(&mut b, 12);
    assert_eq!(lit(&b, id), (true, false), "1.4 s: fired");
    assert_eq!(health(&b, id), full - 3.0);
    rpc(&mut b, id, BLAST, Vec::new());
    assert_eq!(lit(&b, id), (true, false), "busy");
    wait(&mut b, 35);
    assert_eq!(lit(&b, id), (true, false), "5.1 s");
    wait(&mut b, 15);
    assert_eq!(lit(&b, id), (false, false), "6.6 s");
    assert_eq!(health(&b, id), full - 3.0, "one blast");
    rpc(&mut b, id, BLAST, Vec::new());
    assert_eq!(lit(&b, id), (true, true), "again");
}

#[test]
fn only_heat_lights_it() {
    let (mut b, id) = cannon();
    let (e, me) = (entity(&b, id).unwrap(), b.player());
    let mut hit = |ty| {
        let w = b.h.sim.world_mut();
        let mut info = HitInfo::new_damage(Some(me), e, ty, 1.0, Default::default(), Default::default());
        crate::melee::on_attacked(w, e, &mut info);
        flags::has(w, e, BUSY)
    };
    assert!(!hit(crate::combat::damage::GENERIC));
    assert!(hit(crate::combat::damage::HEAT));
}

#[test]
fn a_loaded_cannon_is_not_busy() {
    let (mut b, id) = cannon();
    let e = entity(&b, id).unwrap();
    let w = b.h.sim.world_mut();
    flags::set_local(w, e, BUSY, true);
    let rec = w.get::<crate::entity::saved::Restored>(e).unwrap().0.clone();
    w.entity_mut(e).insert(crate::persist::load::SavedRecord(Box::new(rec)));
    crate::persist::load::post_load(w);
    assert!(!flags::has(w, e, BUSY));
}
