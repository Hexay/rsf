//! A player asleep aboard `boat_block`'s boat through the disk save: `BaseEntity.Save`'s local pose and `ParentInfo`,
//! `BaseEntity.Load`'s `SetParent` for a parent later in the file, before it, gone from it, and one never saved.

use std::time::Duration;

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::{Vec3 as PVec3, v3};

use super::boat_aboard::finished;
use super::boat_block::lab_content;
use super::harness::Harness;
use crate::deployable::ctx;
use crate::entity::bounds::rotation_of;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::math::Vec3;
use crate::world::sav::{SavFile, from_bytes};

pub(super) type Record = rsf_proto::generated::protobuf::Entity;

pub(super) struct Asleep {
    pub(super) h: Harness,
    pub(super) boat: u64,
    pub(super) player: u64,
}

/// The builder asleep on the deck of its boat, which lies at an angle.
pub(super) fn asleep() -> Asleep {
    let mut a = finished();
    let w = a.b.h.sim.world_mut();
    w.get_mut::<Transform>(a.boat).unwrap().rotation.y += 30.0;
    crate::entity::colliders::move_colliders(w, a.boat);
    let deck = crate::entity::bounds::position(w, a.hull).unwrap();
    crate::entity::antihack::teleport(w, a.player, Vec3::new(deck.x + 0.7, deck.y, deck.z + 0.4));
    let (boat, player) = (ctx::net_id(w, a.boat), ctx::net_id(w, a.player));
    a.b.h.disconnect(1);
    a.b.h.advance(Duration::from_millis(200));
    assert_eq!(crate::parent::uid(a.b.h.sim.world(), a.player), boat, "parentSleepers");
    Asleep { h: a.b.h, boat, player }
}

pub(super) fn uid(r: &Record) -> u64 {
    r.base_networkable.as_deref().map_or(0, |b| b.uid.0)
}

pub(super) fn parent_uid(r: &Record) -> Option<u64> {
    r.parent.as_deref().map(|p| p.uid.0)
}

pub(super) fn saved(w: &World) -> SavFile {
    from_bytes(&crate::persist::write::to_bytes(w).0).unwrap()
}

pub(super) fn record(s: &SavFile, id: u64) -> &Record {
    s.entities.iter().find(|r| uid(r) == id).unwrap()
}

pub(super) fn pos_of(r: &Record) -> Vec3 {
    Vec3::from_proto(&r.base_entity.as_deref().unwrap().pos)
}

pub(super) fn started(sav: SavFile) -> Harness {
    Harness::with_content(|_| {}, crate::sim::Content { save: Some(sav), ..lab_content() })
}

pub(super) fn at(w: &World, id: u64) -> Entity {
    w.resource::<NetIndex>().0[&NetId(id)]
}

fn pose(w: &World, id: u64) -> (Vec3, PVec3) {
    let e = at(w, id);
    (w.get::<Transform>(e).unwrap().position, rotation_of(w, e).rotate(v3(0.0, 0.0, 1.0)))
}

fn near(a: PVec3, b: PVec3) -> bool {
    (a.x - b.x).abs().max((a.y - b.y).abs()).max((a.z - b.z).abs()) < 0.001
}

/// The player where it slept on the boat `sav` holds, carried by it, sent under it and let go by it.
fn aboard_again(a: &Asleep, sav: SavFile) {
    let old = a.h.sim.world();
    let local = crate::parent::of(old, at(old, a.player)).unwrap().local;
    let mut h = started(sav);
    let (w, before) = (h.sim.world(), pose(old, a.player));
    let par = crate::parent::of(w, at(w, a.player)).expect("BaseEntity.Load: SetParent");
    assert_eq!((par.uid, par.entity, par.local), (a.boat, at(w, a.boat), local));
    let now = pose(w, a.player);
    assert!(near(now.0.into(), before.0.into()) && near(now.1, before.1), "{now:?} {before:?}");
    let kids = &w.get::<crate::entity::networkable_port::NetChildren>(at(w, a.boat)).unwrap().0;
    assert!(kids.contains(&at(w, a.player)));

    let boat = at(w, a.boat);
    let w = h.sim.world_mut();
    let mut tf = w.get_mut::<Transform>(boat).unwrap();
    tf.position.x += 5.0;
    tf.rotation.y += 60.0;
    h.advance(Duration::from_millis(200));
    let w = h.sim.world();
    let carried = crate::parent::to_world(w, boat, local);
    assert!(near(pose(w, a.player).0.into(), carried), "moves with the boat");

    let out = h.join(2, 11);
    let sent = super::sleeper::entities_of(&out, 2, a.player);
    let sent = sent.first().expect("sent to a joining client");
    assert_eq!((parent_uid(sent), PVec3::from(pos_of(sent))), (Some(a.boat), local));

    h.join(1, 7);
    let w = h.sim.world_mut();
    let player = at(w, a.player);
    crate::entity::player::end_sleeping(w, player);
    crate::entity::antihack::teleport(w, player, Vec3::new(carried.x + 40.0, carried.y, carried.z));
    assert_eq!(crate::parent::uid(w, player), 0, "EndSleeping: RemoveFromTriggers, ForceUpdateTriggers");
}

#[test]
fn a_player_asleep_on_a_boat_is_on_the_same_spot_after_a_restart() {
    let a = asleep();
    let sav = saved(a.h.sim.world());
    let r = record(&sav, a.player);
    let w = a.h.sim.world();
    assert_eq!(parent_uid(r), Some(a.boat), "BaseEntity.Save: ParentInfo");
    assert_eq!(PVec3::from(pos_of(r)), crate::parent::of(w, at(w, a.player)).unwrap().local, "localPosition");
    let index = |s: &SavFile, id| s.entities.iter().position(|r| uid(r) == id).unwrap();
    assert!(index(&sav, a.boat) > index(&sav, a.player), "the parent comes later");
    aboard_again(&a, sav);
}

#[test]
fn a_parent_earlier_in_the_file_carries_its_player_too() {
    let a = asleep();
    let mut sav = saved(a.h.sim.world());
    let i = sav.entities.iter().position(|r| uid(r) == a.player).unwrap();
    let r = sav.entities.remove(i);
    sav.entities.push(r);
    aboard_again(&a, sav);
}

#[test]
fn a_player_whose_parent_is_gone_keeps_the_local_numbers_as_its_place() {
    let a = asleep();
    let mut sav = saved(a.h.sim.world());
    let (pos, parent) = (pos_of(record(&sav, a.player)), parent_uid(record(&sav, a.player)));
    assert_eq!(parent, Some(a.boat));
    sav.entities.retain(|r| uid(r) != a.boat && (uid(r) == a.player || parent_uid(r) != Some(a.boat)));
    let rot = record(&sav, a.player).base_entity.as_deref().unwrap().rot.clone();
    let h = started(sav);
    let w = h.sim.world();
    let fallen = Vec3::new(pos.x, pos.y - super::persist_loaded::FIRST_FALL, pos.z);
    let pos = pose(w, a.player).0;
    assert_eq!(crate::parent::uid(w, at(w, a.player)), 0, "SetParent(null)");
    assert!(near(pos.into(), fallen.into()), "one ServerFall: {pos:?} {fallen:?}");
    let (group, cell) = (w.get::<Networkable>(at(w, a.player)).unwrap().group, w.get::<Player>(at(w, a.player)).unwrap().grid_cell);
    let terrain = w.resource::<crate::world::WorldInfo>().height.height(pos.x, pos.z);
    let grid = w.resource::<crate::entity::visibility::VisibilityGrid>();
    assert_eq!(group, Some(grid.group_id(pos, terrain, crate::entity::player::PLAYER_RANGE)), "UpdateNetworkGroup");
    assert_eq!(cell, Some(crate::entity::player_grid::cell(pos)));
    let again = saved(w);
    let r = record(&again, a.player);
    assert_eq!((parent_uid(r), pos_of(r)), (None, pos));
    let turned = Vec3::from_proto(&r.base_entity.as_deref().unwrap().rot);
    assert_eq!(turned, crate::entity::saved::loaded_euler(Vec3::from_proto(&rot)));
}

#[test]
fn a_player_on_a_parent_that_is_never_saved_is_written_where_it_is() {
    let mut a = asleep();
    let w = a.h.sim.world_mut();
    let boat = at(w, a.boat);
    crate::persist::save_list::disable_saving(w, boat);
    let (pos, facing) = pose(w, a.player);
    let sav = saved(w);
    let r = record(&sav, a.player);
    assert_eq!((parent_uid(r), pos_of(r)), (None, pos), "transform.position");
    let rot = Vec3::from_proto(&r.base_entity.as_deref().unwrap().rot);
    let saved_facing = crate::math::unity::euler(v3(rot.x, rot.y, rot.z)).rotate(v3(0.0, 0.0, 1.0));
    assert!(near(saved_facing, facing), "transform.rotation");
    let h = started(sav);
    let w = h.sim.world();
    assert_eq!((crate::parent::uid(w, at(w, a.player)), pose(w, a.player).0), (0, pos));
}
