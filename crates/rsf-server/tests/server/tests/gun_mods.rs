//! MoveItem into and out of containers inside items: a gun's mods (slots, conflicts, refusals, what
//! is sent), a worn backpack, and the containers a player must not reach.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::Packet;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::UpdateItemContainer;
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::*;
use super::metabolism_fixture::{give, rpc};
use crate::base::flags::DISABLED;
use crate::entity::held::Held;
use crate::entity::inventory::{PlayerInventory, UPDATED_ITEM_CONTAINER, update_active_item};
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::moves::{BELT, Containers, MAIN, WEAR};
use crate::loot::panel::Looting;
use crate::loot::{LootInventory, nested};
use crate::math::Vec3;
use crate::net::NetCommand;
use crate::sim::Content;

pub(super) const GUN: i32 = 9202;
pub(super) const LIGHT: i32 = 9203;
/// Also makes the magazine 1.25 times as large.
pub(super) const LASER: i32 = 9204;
pub(super) const SCOPE: i32 = 9205;
pub(super) const SILENCER: i32 = 9206;
pub(super) const AMMO: i32 = 9211;
const MAGAZINE: i32 = 9207;
pub(super) const PLAIN: i32 = 9208;
pub(super) const PACK: i32 = 9209;
pub(super) const VEST: i32 = 9210;
pub(super) const LAMP: i32 = 9212;
pub(super) const GLASSES: i32 = 9213;
const ATTACH: &str = "assets/test/mod_attach.fx.prefab";

fn item(id: i32, name: &str, slots: &str, components: Value) -> Value {
    json!({"itemid": id, "shortname": name, "stackable": 1, "flags": "0", "itemType": "Generic", "category": "Weapon",
        "occupySlots": slots, "condition": {"enabled": true, "max": 100.0}, "components": components})
}

pub(super) fn content() -> Content {
    let mut files = truth_files();
    let mut entities: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    let mut held = |id: i32, name: &str, chain: Value| {
        let path = format!("assets/test/{name}.entity.prefab");
        let by = |on: bool, scalar: f32, offset: f32| json!({"enabled": on, "scalar": scalar, "offset": offset});
        entities.push(json!({"prefabID": 2_100_000 + id, "path": path, "type": chain[0], "typeChain": chain, "fields": {"handBone": "r_prop",
            "isLight": id == LIGHT, "isSilencer": id == SILENCER,
            "canChangeFireModes": true, "isBurstWeapon": false, "burstCount": if id == SCOPE { 3 } else { -1 }, "sightAimCone": by(id == SCOPE, 0.25, 0.0),
            "magazineCapacity": by(id == LASER, 1.25, 0.0),
            "primaryMagazine": {"ammoType": "item:test.ammo", "capacity": 0, "contents": 0, "definition": {"ammoTypes": "RIFLE_556MM", "builtInSize": 30}},
            "repeatDelay": if id == GUN { json!(0.5) } else { by(id == SILENCER, 0.5, 0.125) },
            "projectileDamage": by(id == SILENCER, 0.75, 1.0), "projectileDistance": by(false, 9.0, 9.0)}}));
        json!({"$type": "ItemModEntity", "entityPrefab": path, "playerOnlyEntity": false})
    };
    let gun = held(GUN, "test.gun", json!(["BaseProjectile", "AttackEntity", "HeldEntity", "BaseEntity"]));
    items.push(item(GUN, "test.gun", "0", json!([gun, {"$type": "ItemModContainer", "capacity": 2, "onlyAllowedContents": "Generic",
        "availableSlots": ["Silencer", "Scope", "UnderBarrel"]}])));
    let glasses = held(GLASSES, "test.binoculars", json!(["Binocular", "AttackEntity", "HeldEntity", "BaseEntity"]));
    items.push(item(GLASSES, "test.binoculars", "None", json!([glasses])));
    for (id, name, slots) in [
        (LIGHT, "test.light", "UnderBarrel"),
        (LASER, "test.laser", "UnderBarrel"),
        (SCOPE, "test.scope", "Scope"),
        (SILENCER, "test.silencer", "Silencer"),
        (MAGAZINE, "test.magazine", "Magazine"),
    ] {
        let entity = held(id, name, json!(["ProjectileWeaponMod", "BaseEntity"]));
        items.push(item(id, name, slots, json!([entity, {"$type": "ItemModSound", "actionType": "OnAttachToWeapon", "effect": ATTACH}])));
    }
    items.push(item(PLAIN, "test.plain", "None", json!([])));
    let mut ammo = item(AMMO, "test.ammo", "None", json!([]));
    ammo["stackable"] = json!(128);
    items.push(ammo);
    let mut pack = item(PACK, "test.pack", "0", json!([{"$type": "ItemModWearable"}, {"$type": "ItemModBackpack", "containerVolumeWhenFilled": 2},
        {"$type": "ItemModContainer", "capacity": 4, "onlyAllowedContents": "Generic", "availableSlots": []}]));
    pack["flags"] = json!("Backpack");
    pack["category"] = json!("Attire");
    items.push(pack);
    let mut vest = item(VEST, "test.vest", "0", json!([{"$type": "ItemModWearable"},
        {"$type": "ItemModContainerArmorSlot", "MinSlots": 1, "MaxSlots": 2, "availableSlots": []}]));
    vest["category"] = json!("Attire");
    items.push(vest);
    let mut lamp = item(LAMP, "test.lamp", "0", json!([{"$type": "ItemModWearable", "emissive": true}]));
    lamp["category"] = json!("Attire");
    items.push(lamp);
    let mut hood = item(crate::weapons::prisoner_hood::PRISONER_HOOD_ITEM_ID, "test.hood", "0", json!([{"$type": "ItemModWearable"}]));
    hood["category"] = json!("Attire");
    items.push(hood);
    files[1] = Value::Array(entities).to_string();
    files[3] = Value::Array(items).to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    truth.pool.insert(ATTACH, 7_100_003);
    Content { truth, ..Default::default() }
}

pub(super) fn harness() -> Harness {
    let mut h = Harness::with_content(|_| (), content());
    h.join(1, 7);
    h.join(2, 8);
    h.wake(1, Vec3::ZERO);
    h.wake(2, Vec3::new(1.0, 0.0, 0.0));
    h
}

fn cs(h: &Harness, conn: u64) -> &Containers {
    &h.sim.world().get::<PlayerInventory>(player(h, conn)).unwrap().containers
}

/// A new gun of `conn`'s: its uid, held entity's net id and contents' uid.
fn gun(h: &mut Harness, conn: u64) -> (u64, u64, u64) {
    let (uid, held) = give(h, conn, GUN, 1);
    let contents = cs(h, conn).item(uid).unwrap().contents.as_ref().unwrap().uid;
    (uid, held, contents)
}

pub(super) fn move_item(h: &mut Harness, uid: u64, container: u64, slot: i8) -> Vec<NetCommand> {
    let mut args = [uid.to_le_bytes(), container.to_le_bytes()].concat();
    args.push(slot as u8);
    args.extend([0u8; 8]);
    let me = player(h, 1);
    let net = h.sim.world().get::<Networkable>(me).unwrap().id.0;
    let mut out = h.send(1, rpc(net, MOVE_ITEM, args));
    out.extend(h.advance(Duration::from_millis(300)));
    out
}

/// Item ids and slots in the container `uid` of conn 1's.
fn inside(h: &Harness, uid: u64) -> Vec<(i32, i32)> {
    nested::find(cs(h, 1), uid).unwrap().items.iter().map(|i| (i.itemid, i.position)).collect()
}

fn held(h: &Harness, id: u64) -> (Option<u64>, bool) {
    let e = h.sim.world().resource::<NetIndex>().0[&NetId(id)];
    let held = h.sim.world().get::<Held>(e).unwrap();
    (held.owner.map(|o| o.0), held.flags & DISABLED != 0)
}

/// The parent `conn` was last sent for the entity.
fn sent_parent(out: &[NetCommand], conn: u64, id: u64) -> Option<u64> {
    let of = |p| match p {
        Packet::Entities(e) if e.entity.base_networkable.as_ref()?.uid.0 == id => Some(e.entity.parent.as_ref().map_or(0, |p| p.uid.0)),
        _ => None,
    };
    packets(out, conn).into_iter().filter_map(of).next_back()
}

/// What `conn`'s client was last sent as the contents of the gun `uid`.
fn sent_contents(out: &[NetCommand], conn: u64, uid: u64) -> Option<Vec<i32>> {
    let of = |p| match p {
        Packet::RpcMessage(r) if r.name_id == UPDATED_ITEM_CONTAINER => UpdateItemContainer::decode(&r.args, rsf_proto::Limits::NONE).ok(),
        _ => None,
    };
    let items = packets(out, conn).into_iter().filter_map(of).flat_map(|u| u.container).flat_map(|c| c.contents);
    items.rev().find(|i| i.uid.0 == uid).map(|i| i.contents.iter().flat_map(|c| &c.contents).map(|i| i.itemid).collect())
}

fn toasted(out: &[NetCommand], phrase: &str) -> bool {
    let has = |p: &Packet| format!("{p:?}").contains(phrase);
    packets(out, 1).iter().any(has)
}

#[test]
fn a_mod_goes_into_the_gun_and_out_again() {
    let mut h = harness();
    let (gun_uid, gun_id, contents) = gun(&mut h, 1);
    let me = player(&h, 1);
    update_active_item(h.sim.world_mut(), me, gun_uid);
    let (uid, mod_id) = give(&mut h, 1, LIGHT, 1);
    h.advance(Duration::from_millis(300));
    let main = cs(&h, 1).0[MAIN].uid;

    let out = move_item(&mut h, uid, contents, -1);
    assert_eq!(inside(&h, contents), [(LIGHT, 0)]);
    assert_eq!(held(&h, mod_id), (Some(gun_id), false));
    assert!(packets(&out, 1).iter().any(|p| matches!(p, Packet::Effect(_))), "the attach sound");
    assert_eq!(sent_contents(&out, 1, gun_uid), Some(vec![LIGHT]), "the inventory update lists the mod in the gun");
    assert_eq!(sent_parent(&out, 1, mod_id), Some(gun_id));
    assert_eq!(sent_parent(&out, 2, mod_id), Some(gun_id), "another player sees it on the gun");

    let out = move_item(&mut h, uid, main, -1);
    assert_eq!(inside(&h, contents), []);
    assert_eq!(nested::parent(cs(&h, 1), uid).unwrap().uid, main);
    assert_eq!(held(&h, mod_id), (None, true));
    assert_eq!(sent_contents(&out, 1, gun_uid), Some(vec![]));
}

#[test]
fn a_right_click_puts_a_mod_into_the_gun_in_hand() {
    let mut h = harness();
    let (gun_uid, _, contents) = gun(&mut h, 1);
    let me = player(&h, 1);
    update_active_item(h.sim.world_mut(), me, gun_uid);
    let (uid, _) = give(&mut h, 1, LIGHT, 1);
    move_item(&mut h, uid, 0, -1);
    assert_eq!(inside(&h, contents), [(LIGHT, 0)]);
}

#[test]
fn a_fitted_mod_changes_the_shots_damage_and_the_rate_of_fire() {
    let mut h = harness();
    let (_, gun_id, contents) = gun(&mut h, 1);
    let (uid, _) = give(&mut h, 1, SILENCER, 1);
    let e = h.sim.world().resource::<NetIndex>().0[&NetId(gun_id)];
    let f = crate::guns::magazine::weapon_fields(h.sim.world(), e).unwrap();
    let read = |h: &mut Harness| {
        let w = h.sim.world_mut();
        let m = crate::guns::attachments::projectile_modifier(w, e, &f);
        (m.damage_scale, m.damage_offset, m.distance_scale, crate::guns::fire::scale_repeat_delay(w, e, &f, f.repeat_delay))
    };
    assert_eq!(read(&mut h), (1.0, 0.0, 1.0, 0.5));
    move_item(&mut h, uid, contents, -1);
    assert_eq!(read(&mut h), (0.75, 1.0, 1.0, 0.375));
    let main = cs(&h, 1).0[MAIN].uid;
    move_item(&mut h, uid, main, -1);
    assert_eq!(read(&mut h), (1.0, 0.0, 1.0, 0.5));
}

#[test]
fn a_gun_takes_only_unbroken_mods_it_has_slots_for() {
    let mut h = harness();
    let (_, _, contents) = gun(&mut h, 1);
    for id in [PLAIN, MAGAZINE, GUN] {
        let (uid, before) = (create_in_main(&mut h, id), cs(&h, 1).clone());
        move_item(&mut h, uid, contents, -1);
        move_item(&mut h, uid, contents, 0);
        assert_eq!(places(cs(&h, 1)), places(&before), "item {id}");
    }
    let (uid, _) = give(&mut h, 1, LIGHT, 1);
    let me = player(&h, 1);
    let mut inv = h.sim.world_mut().get_mut::<PlayerInventory>(me).unwrap();
    nested::item_mut(&mut inv.containers, uid).unwrap().condition = Some((0.0, 100.0));
    move_item(&mut h, uid, contents, -1);
    assert_eq!(inside(&h, contents), [], "a broken mod");
}

fn create_in_main(h: &mut Harness, id: i32) -> u64 {
    give(h, 1, id, 1).0
}

fn places(cs: &Containers) -> Vec<(u64, u64, i32)> {
    let all = [MAIN, BELT, WEAR].map(|c| cs.0[c].items.iter().map(move |i| (i.uid, cs.0[c].uid, i.position)));
    let nested = cs.0.iter().flat_map(|c| &c.items).filter_map(|i| i.contents.as_deref());
    let nested = nested.flat_map(|c| c.items.iter().map(|i| (i.uid, c.uid, i.position)));
    let mut out: Vec<_> = all.into_iter().flatten().chain(nested).collect();
    out.sort_unstable();
    out
}

#[test]
fn a_full_gun_refuses_and_a_conflicting_mod_is_pushed_out() {
    let mut h = harness();
    let (_, _, contents) = gun(&mut h, 1);
    let [light, scope, silencer, laser] = [LIGHT, SCOPE, SILENCER, LASER].map(|id| give(&mut h, 1, id, 1).0);
    move_item(&mut h, light, contents, -1);

    // a free slot, but the under-barrel is taken: the light goes back to the player
    let out = move_item(&mut h, laser, contents, 1);
    assert_eq!(inside(&h, contents), [(LASER, 1)]);
    assert!(cs(&h, 1).find(light).is_some(), "the light is the player's again");
    assert!(toasted(&out, "note.inv"));

    move_item(&mut h, scope, contents, -1);
    assert_eq!(inside(&h, contents), [(LASER, 1), (SCOPE, 0)]);
    let before = places(cs(&h, 1));
    move_item(&mut h, silencer, contents, -1);
    assert_eq!(places(cs(&h, 1)), before, "full, nothing conflicts");

    // no slot named: the first free slot or conflicting mod, here the laser
    move_item(&mut h, light, contents, -1);
    assert_eq!(inside(&h, contents), [(SCOPE, 0), (LIGHT, 1)]);
    assert!(cs(&h, 1).find(laser).is_some());
}

#[test]
fn a_worn_backpacks_contents_move_both_ways() {
    let mut h = harness();
    let me = player(&h, 1);
    let mut pack = crate::item_create::create(h.sim.world_mut(), PACK, 1).unwrap();
    pack.position = crate::item::container::BACKPACK_SLOT;
    let contents = pack.contents.as_ref().unwrap().uid;
    let w = h.sim.world_mut();
    w.get_mut::<PlayerInventory>(me).unwrap().containers.0[WEAR].insert(pack).unwrap();
    let uid = create_in_main(&mut h, PLAIN);
    let main = cs(&h, 1).0[MAIN].uid;
    move_item(&mut h, uid, contents, 2);
    assert_eq!(inside(&h, contents), [(PLAIN, 2)]);
    move_item(&mut h, uid, main, 11);
    assert_eq!((inside(&h, contents), cs(&h, 1).item(uid).map(|i| i.position)), (vec![], Some(11)));
}

/// A gun with a scope in it, in a box standing where conn 2's player does (its entity carries it).
fn boxed_gun(h: &mut Harness) -> (Entity, u64, u64) {
    let carrier = player(h, 2);
    let w = h.sim.world_mut();
    let mut gun = crate::item_create::create(w, GUN, 1).unwrap();
    let scope = crate::item_create::create(w, SCOPE, 1).unwrap();
    let scope_uid = scope.uid;
    let c = gun.contents.as_deref_mut().unwrap();
    c.insert(scope).unwrap();
    let contents = c.uid;
    let uid = w.resource_mut::<crate::entity::NetIds>().take().0;
    let mut inv = crate::item::ItemContainer::server_initialize(uid, 6, 0, 0, crate::item::container::Accept::Any);
    inv.insert(gun).unwrap();
    w.entity_mut(carrier).insert(LootInventory(inv));
    (carrier, contents, scope_uid)
}

#[test]
fn nobody_elses_containers_are_reachable() {
    let mut h = harness();
    let (_, _, theirs) = gun(&mut h, 2);
    let (scope, _) = give(&mut h, 2, SCOPE, 1);
    let them = player(&h, 2);
    let mut inv = h.sim.world_mut().get_mut::<PlayerInventory>(them).unwrap();
    let item = inv.containers.0.iter_mut().find_map(|c| c.remove(scope)).unwrap();
    inv.containers.0.iter_mut().find_map(|c| nested::container_mut(c, theirs)).unwrap().insert(item).unwrap();
    let (boxed, box_contents, box_scope) = boxed_gun(&mut h);
    let main = cs(&h, 1).0[MAIN].uid;
    let (light, _) = give(&mut h, 1, LIGHT, 1);
    let in_box = |h: &Harness| {
        let l = h.sim.world().get::<LootInventory>(boxed).unwrap();
        let mods = nested::container(&l.0, box_contents).unwrap();
        [&l.0, mods].map(|c| c.items.iter().map(|i| (i.uid, i.position)).collect::<Vec<_>>())
    };
    let state = |h: &Harness| (places(cs(h, 1)), places(cs(h, 2)), in_box(h));

    let before = state(&h);
    for contents in [theirs, box_contents] {
        let out = move_item(&mut h, light, contents, -1);
        assert!(toasted(&out, "error_invalidcontainer"));
    }
    for uid in [scope, box_scope] {
        let out = move_item(&mut h, uid, main, -1);
        assert!(toasted(&out, "error_invaliditem"));
    }
    assert_eq!(state(&h), before);
}

#[test]
fn a_gun_in_the_open_box_takes_a_mod_and_pushes_out_its_rival() {
    let mut h = harness();
    let (boxed, contents, _) = boxed_gun(&mut h);
    let me = player(&h, 1);
    h.sim.world_mut().entity_mut(me).insert(Looting { source: Some(boxed), send_at: None, containers: Vec::new() });
    let mods = |h: &Harness| {
        let l = h.sim.world().get::<LootInventory>(boxed).unwrap();
        nested::container(&l.0, contents).unwrap().items.iter().map(|i| (i.itemid, i.position)).collect::<Vec<_>>()
    };
    let [light, laser] = [LIGHT, LASER].map(|id| give(&mut h, 1, id, 1).0);
    move_item(&mut h, light, contents, -1);
    assert_eq!(mods(&h), [(SCOPE, 0), (LIGHT, 1)]);
    move_item(&mut h, laser, contents, -1);
    assert_eq!(mods(&h), [(SCOPE, 0), (LASER, 1)]);
    let plain = create_in_main(&mut h, PLAIN);
    move_item(&mut h, plain, contents, -1);
    assert_eq!(mods(&h), [(SCOPE, 0), (LASER, 1)]);
    assert!(cs(&h, 1).find(light).is_some() && cs(&h, 1).find(plain).is_some());
}
