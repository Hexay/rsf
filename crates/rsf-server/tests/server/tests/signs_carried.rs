//! A painted sign or frame keeps its picture through pickup and placing (`SignContent`), and a poster takes a photo.

use std::time::Duration;

use rsf_deploy::file_storage::{Kind, crc};
use rsf_net::{Packet, Payload, RpcMessage};
use serde_json::{Value, json};

use super::building::{aim, h};
use super::building_deploy::slope_normal;
use super::building_fixture::{WORKBENCH, content_patched};
use super::building_harness::Builder;
use super::car_lift_car::{id, spawn};
use super::damage_fixture::Fight;
use super::harness::{Harness, packets};
use super::held_tools::{call, content_with};
use super::instant_camera::jpg;
use super::pumpkin_paint::{PNG, drawing_of};
use crate::entity::inventory::PlayerInventory;
use crate::item::Item;
use crate::math::Vec3;
use crate::net::NetCommand;

const CONTENT: u32 = 0x7714_0001;
const CONTENT_PATH: &str = "assets/test/signcontent.prefab";
const RECEIVE_IMAGE: u32 = 7_100_001;
const POSTER: u32 = 0x7714_0002;
/// The fixture's workbench stands in for the sign.
pub const SIGN: u32 = WORKBENCH;
pub const SIGN_ITEM: &str = "workbench1";

fn edit(file: &mut String, f: impl FnOnce(&mut Vec<Value>)) {
    let mut all: Vec<Value> = serde_json::from_str(file).unwrap();
    f(&mut all);
    *file = Value::Array(all).to_string();
}

fn as_sign(files: &mut [String], class: &str) {
    edit(&mut files[1], |entities| {
        let sign = entities.iter_mut().find(|e| e["prefabID"] == SIGN).unwrap();
        sign["type"] = json!(class);
        sign["typeChain"] = json!([class, "DecayEntity", "BaseCombatEntity", "BaseEntity"]);
        sign["fields"] = json!({"startHealth": 50.0, "paintableSources": [null], "pickup": {"enabled": true, "itemCount": 1,
            "itemTarget": format!("item:{SIGN_ITEM}"), "requireBuildingPrivilege": false, "requireEmptyInv": false,
            "requireHammer": false, "setConditionFromHealth": false, "subtractCondition": 0.0}});
        let kept = if class == "BaseSculpture" {
            json!(["AssociatedSculptureStorage", "BaseEntity"])
        } else {
            json!(["SignContent", "ImageStorageEntity", "BaseEntity"])
        };
        entities.push(json!({"prefabID": CONTENT, "path": CONTENT_PATH, "type": kept[0], "typeChain": kept, "fields": {}}));
    });
    let kind = if class == "BaseSculpture" { "ItemModSculpture" } else { "ItemModSign" };
    edit(&mut files[3], |items| {
        let item = items.iter_mut().find(|i| i["shortname"] == SIGN_ITEM).unwrap();
        item["stackable"] = json!(5);
        item["condition"] = json!({"enabled": false, "max": 0.0});
        item["components"].as_array_mut().unwrap().push(json!({"$type": kind, "entityPrefab": CONTENT_PATH}));
    });
}

pub fn sign_content(class: &str) -> crate::sim::Content {
    let mut content = content_patched(&[], |files| as_sign(files, class));
    content.truth.pool.insert("ReceiveImage", RECEIVE_IMAGE);
    content
}

pub fn at_spawn(c: &mut crate::config::ServerConfig) {
    c.spawn_point = Some(([0.0, h(0.0), 0.0], Some(0.0)));
}

fn with_sign(class: &str) -> Builder {
    Builder::new(Harness::with_content(at_spawn, sign_content(class)))
}

pub fn send(b: &mut Builder, entity: u64, key: &str, args: Vec<u8>) -> Vec<Packet> {
    let decls = crate::rpc_surface::by_id();
    let name_id = *decls.iter().find(|(_, d)| d.iter().any(|d| d.key == key)).unwrap().0;
    let mut out: Vec<NetCommand> = b.h.send(1, RpcMessage { entity, name_id, args }.encode().unwrap());
    out.extend(b.h.advance(Duration::from_millis(600)));
    packets(&out, 1)
}

pub fn place(b: &mut Builder, held: u64) -> (u64, Vec<Packet>) {
    let at = aim(b, SIGN, rsf_physics::v3(2.0, h(2.0), 0.0), slope_normal(), 0.0);
    let sent = b.place(held, &at);
    let placed = b.spawned(SIGN);
    assert_eq!(placed.len(), 1, "one sign stands");
    (placed[0].0, sent)
}

pub fn sign_items(b: &Builder) -> Vec<Item> {
    let inv = b.h.sim.world().get::<PlayerInventory>(b.player()).unwrap();
    let named = b.h.sim.world().resource::<crate::truth::ItemDefinitions>().by_name(SIGN_ITEM).unwrap().itemid;
    inv.containers.0.iter().flat_map(|c| &c.items).filter(|i| i.itemid == named).cloned().collect()
}

fn image_of(b: &mut Builder, content: u64) -> Vec<Vec<u8>> {
    let sent = send(b, content, "ImageStorageEntity.ImageRequested", vec![]);
    let image = |p| match p {
        Packet::RpcMessage(r) if r.name_id == RECEIVE_IMAGE => Some(r.args),
        _ => None,
    };
    sent.into_iter().filter_map(image).collect()
}

fn sized(data: &[u8]) -> Vec<u8> {
    [&u32::try_from(data.len()).unwrap().to_le_bytes(), data].concat()
}

/// The last record of `entity` among the packets.
fn record(sent: &[Packet], entity: u64) -> Option<rsf_proto::generated::protobuf::Entity> {
    let of = |p: &Packet| match p {
        Packet::Entities(e) if super::building::id_of(&e.entity) == entity => Some(e.entity.clone()),
        _ => None,
    };
    sent.iter().filter_map(of).next_back()
}

fn carried(class: &str, update: &str, args: Vec<u8>, crcs: impl Fn(&rsf_proto::generated::protobuf::Entity) -> Vec<u32>) {
    let mut b = with_sign(class);
    let held = b.hold(SIGN_ITEM);
    let (sign, _) = place(&mut b, held);
    let painted = crc(PNG, Kind::Png);
    let sent = send(&mut b, sign, update, args);
    assert_eq!(crcs(&record(&sent, sign).unwrap()), [painted]);

    let sent = send(&mut b, sign, "BaseCombatEntity.RPC_PickupStart", vec![]);
    assert!(b.spawned(SIGN).is_empty(), "picked up");
    let items = sign_items(&b);
    assert_eq!(items.len(), 1);
    let content = items[0].instance_data.as_ref().expect("its picture's entity").sub_entity.0;
    let kept = record(&sent, content).expect("sent to the item's owner").paintable_sign.unwrap();
    assert_eq!((kept.crcs, kept.edit_history), (vec![painted], vec![]));
    assert_eq!(image_of(&mut b, content), [sized(PNG)]);

    b.give_main(SIGN_ITEM, 1);
    assert_eq!(sign_items(&b).len(), 2, "a painted one doesn't stack");
    let held = items[0].held_entity;
    let player = b.player();
    crate::entity::inventory::update_active_item(b.h.sim.world_mut(), player, items[0].uid);
    b.h.advance(Duration::from_millis(1100));
    let (again, sent) = place(&mut b, held);
    assert_eq!(crcs(&record(&sent, again).unwrap()), [painted]);
    assert!(b.spawned(CONTENT).is_empty(), "the content goes with the used item");
    let e = b.spawned(SIGN)[0].1;
    let w = b.h.sim.world_mut();
    assert_eq!(crate::entity::file_storage::get(w, e, painted, Kind::Png as u8, 0).as_deref(), Some(PNG));
    let sign = crate::deployable::signs::state::current(w, e).unwrap();
    assert_eq!(sign.edit_history, [7], "who painted it is still known");
}

#[test]
fn a_painted_sign_keeps_its_picture_when_it_is_moved() {
    let ids = |e: &rsf_proto::generated::protobuf::Entity| e.sign.as_ref().unwrap().image_ids.clone();
    carried("Signage", "Signage.UpdateSign", drawing_of(0, PNG), ids);
}

/// A record's list is never null once read, not even an empty one, so vanilla's `foreach` over it holds too.
#[test]
fn a_painted_sign_loaded_without_an_edit_history_is_picked_up() {
    let mut b = with_sign("Signage");
    let held = b.hold(SIGN_ITEM);
    let (sign, _) = place(&mut b, held);
    send(&mut b, sign, "Signage.UpdateSign", drawing_of(0, PNG));
    let e = b.spawned(SIGN)[0].1;
    crate::deployable::signs::state::edit(b.h.sim.world_mut(), e, |_, s| s.edit_history.clear());

    let h = super::persist::restart_with(b.h.sim.world(), sign_content("Signage"), at_spawn);
    let mut b = Builder::new(h);
    let sent = send(&mut b, sign, "BaseCombatEntity.RPC_PickupStart", vec![]);
    assert!(b.spawned(SIGN).is_empty(), "picked up");
    let content = sign_items(&b)[0].instance_data.as_ref().expect("its picture's entity").sub_entity.0;
    let kept = record(&sent, content).expect("sent to the item's owner").paintable_sign.unwrap();
    assert_eq!(kept.crcs, [crc(PNG, Kind::Png)]);
}

#[test]
fn a_photo_frame_keeps_its_drawing_when_it_is_moved() {
    let ids = |e: &rsf_proto::generated::protobuf::Entity| vec![e.photo_frame.as_ref().unwrap().overlay_image_crc];
    carried("PhotoFrame", "PhotoFrame.UpdateSign", sized(PNG), ids);
}

#[test]
fn a_blank_sign_is_picked_up_without_content() {
    let mut b = with_sign("Signage");
    let held = b.hold(SIGN_ITEM);
    let (sign, _) = place(&mut b, held);
    send(&mut b, sign, "BaseCombatEntity.RPC_PickupStart", vec![]);
    let items = sign_items(&b);
    assert_eq!(items.len(), 1);
    assert!(items[0].instance_data.is_none());
    assert!(b.spawned(CONTENT).is_empty());
}

#[test]
fn a_wanted_poster_takes_a_photo_up_to_1024_wide() {
    let mut f = Fight::with(content_with(|entities, components| {
        let zero = json!({"x": 0.0, "y": 0.0, "z": 0.0});
        components.push(json!({"prefabID": POSTER, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": [],
            "bounds": {"center": zero, "extents": {"x": 0.2, "y": 0.2, "z": 0.2}}}));
        entities.push(json!({"prefabID": POSTER, "path": "assets/test/poster.prefab", "flags": 0, "type": "WantedPoster",
            "typeChain": ["WantedPoster", "DecayEntity", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}));
    }));
    let at = Vec3::new(f.a_pos.x, f.a_pos.y + 1.0, f.a_pos.z + 1.0);
    let poster = spawn(f.h.sim.world_mut(), POSTER, at, None);
    let net = id(f.h.sim.world(), poster);
    let mut put = |data: &[u8]| {
        f.wait(0.6);
        let args = [&9u64.to_le_bytes()[..], &sized(b"Bob"), &sized(data)].concat();
        call(&mut f, net, "WantedPoster.UpdatePoster", args);
        let w = f.h.sim.world();
        let r = w.get::<crate::entity::saved::Restored>(poster).unwrap();
        r.0.wanted_poster.as_deref().map(|p| (p.player_id, p.image_crc))
    };
    assert_eq!(put(&jpg(1025)), Some((9, 0)), "too wide");
    assert_eq!(put(&jpg(1024)), Some((9, crc(&jpg(1024), Kind::Jpg))));
}
