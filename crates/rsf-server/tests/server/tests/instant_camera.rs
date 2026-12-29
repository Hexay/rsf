//! The instant camera: the JPG its owner sends becomes a photo item whose entity keeps, sends and finally drops it.

use rsf_deploy::file_storage::{Kind, crc};
use rsf_net::{Packet, RpcMessage};
use serde_json::json;

use super::damage_fixture::{Fight, player};
use super::harness::{kicked, packets};
use super::held_tools::{call, content_and_items, holding_in};
use super::metabolism_fixture::rpc;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex, file_storage};
use crate::item::Item;
use crate::net::NetCommand;

const CAMERA: i32 = 9101;
const PHOTO: i32 = 9102;
const PHOTO_ENTITY: u32 = 0x7713_0001;
const SHOT: &str = "assets/test/shot.prefab";
const FLASH: &str = "assets/test/flash.prefab";
const TOGGLE: &str = "assets/test/flash_toggle.prefab";
const SHOT_ID: u32 = 7_100_004;
const FLASH_ID: u32 = 7_100_005;
const TOGGLE_ID: u32 = 7_100_006;
const RECEIVE_IMAGE: u32 = 7_100_001;
const REQUEST_FILE: u32 = 7_100_002;
const RECEIVE_FILE: u32 = 7_100_003;

/// A baseline JPG of one component, `w` × 480.
pub fn jpg(w: u16) -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0];
    b.extend([0xFF, 0xC0, 0, 11, 8, 1, 0xE0]);
    b.extend(w.to_be_bytes());
    b.extend([1, 1, 0x11, 0]);
    b.extend([0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0, 0x12, 0x34, 0xFF, 0, 0x56, 0xFF, 0xD9]);
    b
}

fn sized(data: &[u8]) -> Vec<u8> {
    let mut args = u32::try_from(data.len()).unwrap().to_le_bytes().to_vec();
    args.extend(data);
    args
}

fn with_camera() -> (Fight, u64, u64) {
    let tool = "assets/test/camera.entity.prefab";
    let photo = "assets/test/photo.entity.prefab";
    let items = vec![
        json!({"itemid": CAMERA, "shortname": "tool.instant_camera", "stackable": 1, "flags": "0", "itemType": "Generic",
            "category": "Tool", "condition": {"enabled": true, "max": 50.0},
            "components": [{"$type": "ItemModEntity", "entityPrefab": tool, "playerOnlyEntity": false}]}),
        json!({"itemid": PHOTO, "shortname": "photo", "stackable": 1, "flags": "0", "itemType": "Generic", "category": "Misc",
            "components": [{"$type": "ItemModPhoto", "entityPrefab": photo}]}),
    ];
    let mut content = content_and_items(
        |entities, _| {
            entities.push(json!({"prefabID": 2_000_000 + CAMERA, "path": tool, "type": "InstantCameraTool",
                "typeChain": ["InstantCameraTool", "HeldEntity", "BaseEntity"], "fields": {"handBone": "r_prop",
                "photoItem": "item:photo", "resolutionX": 854, "resolutionY": 480, "screenshotEffect": SHOT, "flashEffect": FLASH, "flashToggleEffect": TOGGLE}}));
            entities.push(json!({"prefabID": PHOTO_ENTITY, "path": photo, "type": "PhotoEntity",
                "typeChain": ["PhotoEntity", "ImageStorageEntity", "BaseEntity"], "fields": {}}));
        },
        items,
    );
    let names = [("ReceiveImage", RECEIVE_IMAGE), ("SV_RequestFile", REQUEST_FILE), ("CL_ReceiveFile", RECEIVE_FILE)];
    for (name, id) in names.into_iter().chain([(SHOT, SHOT_ID), (FLASH, FLASH_ID), (TOGGLE, TOGGLE_ID)]) {
        content.truth.pool.insert(name, id);
    }
    holding_in(content, CAMERA)
}

fn photos(f: &Fight) -> Vec<Item> {
    let inv = f.h.sim.world().get::<PlayerInventory>(player(&f.h, 1)).unwrap();
    inv.containers.0.iter().flat_map(|c| &c.items).filter(|i| i.itemid == PHOTO).cloned().collect()
}

fn replies(out: &[NetCommand], conn: u64, name: u32) -> Vec<RpcMessage> {
    let rpc = |p| match p {
        Packet::RpcMessage(r) if r.name_id == name => Some(*r),
        _ => None,
    };
    packets(out, conn).into_iter().filter_map(rpc).collect()
}

/// The camera effects B hears: id and source.
fn effects(out: &[NetCommand]) -> Vec<(u32, u64)> {
    let of = |p| match p {
        Packet::Effect(e) if (SHOT_ID..=TOGGLE_ID).contains(&e.0.pooledstringid) => Some((e.0.pooledstringid, e.0.source)),
        _ => None,
    };
    packets(out, 2).into_iter().filter_map(of).collect()
}

#[test]
fn the_flash_adds_its_effect_once_switched_on() {
    let (mut f, _, camera) = with_camera();
    let me = f.h.sim.world().get::<crate::entity::Networkable>(player(&f.h, 1)).unwrap().id.0;
    let out = call(&mut f, me, "BasePlayer.ReqLightToggleEntity", camera.to_le_bytes().to_vec());
    assert_eq!(effects(&out), [(TOGGLE_ID, 0)]);
    assert_eq!(effects(&take(&mut f, camera, &jpg(854))), [(SHOT_ID, 7), (FLASH_ID, 7)]);
}

fn take(f: &mut Fight, camera: u64, data: &[u8]) -> Vec<NetCommand> {
    call(f, camera, "InstantCameraTool.TakePhoto", sized(data))
}

#[test]
fn a_photo_keeps_its_picture_and_sends_it_to_who_asks() {
    let (mut f, uid, camera) = with_camera();
    let data = jpg(854);
    let out = take(&mut f, camera, &data);
    let taken = photos(&f);
    assert_eq!(taken.len(), 1);
    let owner = &taken[0].ownership.as_ref().unwrap()[0];
    assert_eq!(owner.reason.as_deref(), Some("ownership.photographed"));
    let entity = taken[0].instance_data.as_ref().unwrap().sub_entity.0;
    let id = crc(&data, Kind::Jpg);
    let last = packets(&out, 1)
        .into_iter()
        .filter_map(|p| match p {
            Packet::Entities(e) if super::building::id_of(&e.entity) == entity => e.entity.photo.clone(),
            _ => None,
        })
        .next_back()
        .expect("the photo's entity is sent to its owner");
    assert_eq!((last.photographer_steam_id, last.image_crc), (7, id));
    assert_eq!(effects(&out), [(SHOT_ID, 7)]);
    let w = f.h.sim.world();
    let camera_item = w.get::<PlayerInventory>(player(&f.h, 1)).unwrap().containers.item(uid).unwrap().condition;
    assert_eq!(camera_item, Some((49.0, 50.0)));

    let image = call(&mut f, entity, "ImageStorageEntity.ImageRequested", vec![]);
    let image = replies(&image, 1, RECEIVE_IMAGE);
    assert_eq!(image.iter().map(|r| r.args.clone()).collect::<Vec<_>>(), [sized(&data)]);

    let mut ask = id.to_le_bytes().to_vec();
    ask.push(Kind::Jpg as u8);
    ask.extend(RECEIVE_FILE.to_le_bytes());
    let out = f.h.send(2, rpc(entity, REQUEST_FILE, ask));
    let mut expected = id.to_le_bytes().to_vec();
    expected.extend(sized(&data));
    expected.extend([0, 0, 0, 0, Kind::Jpg as u8]);
    assert_eq!(replies(&out, 2, RECEIVE_FILE).into_iter().map(|r| r.args).collect::<Vec<_>>(), [expected]);
}

#[test]
fn a_dead_photo_takes_its_file_along() {
    let (mut f, _, camera) = with_camera();
    let data = jpg(640);
    take(&mut f, camera, &data);
    let entity = photos(&f)[0].instance_data.as_ref().unwrap().sub_entity.0;
    let w = f.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(entity)];
    assert!(file_storage::get(w, e, crc(&data, Kind::Jpg), 1, 0).is_some());
    crate::entity::kill::kill(w, e);
    assert!(file_storage::get(w, e, crc(&data, Kind::Jpg), 1, 0).is_none());
}

#[test]
fn a_picture_the_camera_cannot_take_leaves_no_photo() {
    let (mut f, _, camera) = with_camera();
    let mut trailing = jpg(854);
    trailing.push(0);
    let mut progressive = jpg(854);
    progressive[21] = 0xC2;
    let huge = [jpg(854), vec![0; 102_400]].concat();
    for bad in [jpg(855), trailing, progressive, huge, b"not a picture".to_vec()] {
        let out = take(&mut f, camera, &bad);
        assert_eq!(kicked(&out, 1), None);
        assert!(photos(&f).is_empty());
        f.wait(0.5);
    }
    let out = take(&mut f, camera, &[]);
    assert_eq!(kicked(&out, 1).as_deref(), Some("RPC Error in TakePhoto"));
}

#[test]
fn only_the_owner_takes_a_photo() {
    let (mut f, _, camera) = with_camera();
    let id = *crate::rpc_surface::by_id().iter().find(|(_, d)| d.iter().any(|d| d.key == "InstantCameraTool.TakePhoto")).unwrap().0;
    f.h.send(2, rpc(camera, id, sized(&jpg(854))));
    assert!(photos(&f).is_empty());
}

#[test]
fn the_file_table_answers_only_its_own_keys() {
    use rsf_deploy::file_storage::FileDb;
    let mut db = file_storage::SqliteFiles::memory().unwrap();
    let big = 0xF000_0001;
    db.insert_or_replace(big, b"one", u64::MAX - 1, Kind::Jpg, 3);
    assert_eq!(db.select(big, 1, u64::MAX - 1, 3).as_deref(), Some(&b"one"[..]));
    assert_eq!(db.select(big, 0, u64::MAX - 1, 3), None);
    assert_eq!(db.select(big, 1, 5, 3), None);
    db.insert_or_replace(big, b"two", 5, Kind::Jpg, 0);
    assert_eq!(db.select(big, 1, u64::MAX - 1, 3), None, "one row a crc");
    db.delete(big, 0, 5);
    assert!(db.select(big, 1, 5, 0).is_some());
    db.delete_by_entity(5);
    assert_eq!(db.select(big, 1, 5, 0), None);
}
