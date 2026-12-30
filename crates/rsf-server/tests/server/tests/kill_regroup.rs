//! `Kill` runs `UpdateNetworkGroup` first (BaseEntity.DoServerDestroy → SetParent(null)): an
//! entity moved out of a viewer's cells (a sunk junk pile) reaches it with one EntityDestroy.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use rsf_physics::{quat, v3};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{ItemInstanceData, ParentInfo};

use super::gather::player;
use super::harness::*;
use crate::base::slots::Child;
use crate::entity::associated::update_parent;
use crate::entity::groups::Groups;
use crate::entity::held::{Held, Vis};
use crate::entity::{NetId, NetIndex, Networkable, Transform, kill::kill, regroup, saved::Restored, spawn::create_prefab};
use crate::item::Item;
use crate::math::Vec3;
use crate::net::ConnId;
use crate::testing::synthetic::BARREL;
use crate::truth::{ItemDefinitions, associated::AssociatedDef};
use crate::weapons::world_object::Parented;

const ATTACH: u32 = 1_563_909_777;

fn destroys(out: &[crate::net::NetCommand], id: u64) -> usize {
    packets(out, 1).iter().filter(|p| matches!(p, Packet::EntityDestroy(d) if d.id == id)).count()
}

#[test]
fn a_kill_in_sight_sends_the_pair() {
    let mut p = player();
    let barrel = p.spawn(BARREL, Vec3::new(2.0, 0.0, 0.0));
    p.h.advance(Duration::from_secs(1));
    let w = p.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(barrel)];
    kill(w, e);
    let out = p.h.advance(Duration::from_millis(5));
    assert_eq!(destroys(&out, barrel), 2);
}

/// Destroys the viewer (at the map's centre) gets for a child in sight whose local pose, under the
/// parent 400 m off that `attach` gives it, would be out of sight as a world pose.
fn child_destroys(attach: impl FnOnce(&mut World, Entity, NetId)) -> usize {
    let mut p = player();
    let parent = NetId(p.spawn(BARREL, Vec3::new(400.0, 0.0, 0.0)));
    let child = p.spawn(BARREL, Vec3::new(2.0, 1.0, 0.0));
    p.h.advance(Duration::from_secs(1));
    let w = p.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(child)];
    w.get_mut::<Transform>(e).unwrap().position = Vec3::new(-398.0, 1.0, 0.0);
    attach(w, e, parent);
    kill(w, e);
    destroys(&p.h.advance(Duration::from_millis(5)), child)
}

#[test]
fn a_killed_slot_child_keeps_its_parents_cell() {
    let n = child_destroys(|w, e, parent| {
        w.entity_mut(e).insert(Child { parent, bone: 0 });
    });
    assert_eq!(n, 2);
}

#[test]
fn a_killed_restored_child_keeps_its_parents_cell() {
    let n = child_destroys(|w, e, parent| {
        restored_under(w, e, parent.0);
    });
    assert_eq!(n, 2);
}

/// A gun in a turret's bone: its owner is the turret, not a player (`MountedWeapon`, `AutoTurret`).
fn in_turret(w: &mut World, gun: Entity, turret: NetId) {
    w.entity_mut(gun).insert(Held {
        item_uid: 0,
        owner: Some(turret),
        bone: ATTACH,
        flags: 0,
        vis: Vis::Invis,
        holster_visible: false,
    });
}

#[test]
fn a_killed_turrets_gun_keeps_its_turrets_cell() {
    assert_eq!(child_destroys(in_turret), 2, "an auto turret's");
    let n = child_destroys(|w, e, turret| {
        in_turret(w, e, turret);
        let parent = w.resource::<NetIndex>().0[&turret];
        w.entity_mut(e).insert(Parented { parent, bone: ATTACH, local_pos: v3(0.0, 0.0, 0.0), local_rot: quat(0.0, 0.0, 0.0, 1.0) });
    });
    assert_eq!(n, 2, "a mounted weapon's");
}

#[test]
fn a_killed_guns_mod_keeps_the_boats_cell() {
    let n = child_destroys(|w, weapon_mod, boat| {
        let [turret, gun] = [(); 2].map(|()| create_prefab(w, BARREL, Vec3::ZERO, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap());
        let id = |w: &World, e| w.get::<Networkable>(e).unwrap().id;
        let parent = w.resource::<NetIndex>().0[&boat];
        w.entity_mut(turret).insert(Parented { parent, bone: 0, local_pos: v3(0.0, 0.0, 0.0), local_rot: quat(0.0, 0.0, 0.0, 1.0) });
        let (turret, gun_id) = (id(w, turret), id(w, gun));
        in_turret(w, gun, turret);
        in_turret(w, weapon_mod, gun_id);
    });
    assert_eq!(n, 2);
}

fn restored_under(w: &mut World, e: Entity, parent: u64) {
    let mut r = w.get::<Restored>(e).unwrap().clone();
    r.0.parent = Some(Box::new(ParentInfo { uid: NetworkableId(parent), bone: 0 }));
    w.entity_mut(e).insert(r);
}

/// `ItemModAssociatedEntity.UpdateParent` with nobody to parent to: a saved phone leaves its owner's cell
/// for the origin's (its local pose is zero), and its later kill happens there.
#[test]
fn a_restored_associated_entity_unparents_to_the_origins_cell() {
    let mut p = player();
    let owner = p.spawn(BARREL, Vec3::new(100.0, 0.0, 0.0));
    let phone = p.spawn(BARREL, Vec3::ZERO);
    p.h.advance(Duration::from_secs(1));
    let w = p.h.sim.world_mut();
    let scrap = w.resource::<ItemDefinitions>().by_name("scrap").unwrap().itemid;
    let def = AssociatedDef { prefab: BARREL, auto_create: true, allow_null_parenting: true, allow_held_entity_parenting: false, sign: false, cassette: false, owned_by_parent: false };
    let defs = w.resource::<ItemDefinitions>().iter().cloned().map(|mut d| {
        d.associated = (d.itemid == scrap).then_some(def);
        d
    });
    let defs = ItemDefinitions::new(defs.collect::<Vec<_>>());
    let mut item = Item::new(1, defs.get(scrap).unwrap(), 1, 0);
    item.instance_data = Some(Box::new(ItemInstanceData { sub_entity: NetworkableId(phone), ..Default::default() }));
    w.insert_resource(defs);
    let e = w.resource::<NetIndex>().0[&NetId(phone)];
    let origin = w.get::<Networkable>(e).unwrap().group.unwrap();
    restored_under(w, e, owner);
    regroup::update_world_entity_group(w, e);
    assert_ne!(w.get::<Networkable>(e).unwrap().group, Some(origin), "the owner's cell is another one");
    p.h.advance(Duration::from_millis(200));
    let w = p.h.sim.world_mut();
    // the map is too small for a viewer of the owner who doesn't see the origin
    w.resource_mut::<Groups>().unsubscribe(origin, ConnId(1));
    update_parent(w, &item, None);
    assert_eq!(w.get::<Networkable>(e).unwrap().group, Some(origin));
    assert_eq!(destroys(&p.h.advance(Duration::from_millis(5)), phone), 1, "unparented");
    kill(p.h.sim.world_mut(), e);
    assert_eq!(destroys(&p.h.advance(Duration::from_millis(5)), phone), 0, "killed at the origin");
}

/// `UnStick` clears `parentEntity`, also under a parent that lives on (BoatBuildingStation.UnStickExplosives).
#[test]
fn an_unstuck_restored_entity_has_no_parent() {
    let mut p = player();
    let parent = p.spawn(BARREL, Vec3::new(4.0, 0.0, 0.0));
    let stuck = p.spawn(BARREL, Vec3::new(5.0, 0.0, 0.0));
    let w = p.h.sim.world_mut();
    let [host, e] = [parent, stuck].map(|id| w.resource::<NetIndex>().0[&NetId(id)]);
    restored_under(w, e, parent);
    w.entity_mut(e).insert(Parented { parent: host, bone: 0, local_pos: v3(1.0, 0.0, 0.0), local_rot: quat(0.0, 0.0, 0.0, 1.0) });
    crate::weapons::explosive::stick::unstick(w, e);
    assert_eq!(crate::children::parent_of(w, e), None);
    assert!((crate::entity::bounds::world_frame(w, e).0.x - 5.0).abs() < 0.01, "where it is");
}

#[test]
fn a_kill_after_moving_out_of_sight_sends_one_destroy_and_no_group_change() {
    let mut p = player();
    let barrel = p.spawn(BARREL, Vec3::new(2.0, 0.0, 0.0));
    p.h.advance(Duration::from_secs(1));
    let w = p.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(barrel)];
    w.get_mut::<Transform>(e).unwrap().position.x += 600.0;
    kill(w, e);
    let out = p.h.advance(Duration::from_millis(5));
    assert_eq!(destroys(&out, barrel), 1);
    let moved = packets(&out, 1).iter().any(|p| matches!(p, Packet::GroupChange(g) if g.id == barrel));
    assert!(!moved, "the new cell's subscribers get the GroupChange, not this viewer");
}
