//! A picture painted on clothing is kept, seen by whoever asks, and costs the item condition.

use rsf_deploy::file_storage::{Kind, crc};
use rsf_net::Packet;
use serde_json::json;

use super::damage_fixture::{Fight, player};
use super::harness::packets;
use super::held_tools::{call, content_and_items};
use super::metabolism_fixture::give;
use super::pumpkin_paint::PNG;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex, file_storage};
use crate::item::Item;

const SHIRT: i32 = 9103;
const STORAGE: u32 = 0x7715_0001;
const UPDATE: &str = "PaintedItemStorageEntity.Server_UpdateImage";
const REQUEST_FILE: u32 = 7_100_002;
const RECEIVE_FILE: u32 = 7_100_003;
const WEAR: usize = 2;

fn sized(data: &[u8]) -> Vec<u8> {
    [&u32::try_from(data.len()).unwrap().to_le_bytes(), data].concat()
}

/// A carries a paintable shirt: its uid and its storage entity.
fn with_shirt() -> (Fight, u64, u64) {
    let path = "assets/test/painteditemstorage.prefab";
    let shirt = json!({"itemid": SHIRT, "shortname": "test.shirt", "stackable": 1, "flags": "0", "itemType": "Generic",
        "category": "Attire", "condition": {"enabled": true, "max": 100.0},
        "components": [{"$type": "ItemModPaintable", "entityPrefab": path}]});
    let mut content = content_and_items(
        |entities, _| {
            entities.push(json!({"prefabID": STORAGE, "path": path, "type": "PaintedItemStorageEntity",
                "typeChain": ["PaintedItemStorageEntity", "BaseEntity"], "fields": {}}));
        },
        vec![shirt],
    );
    content.truth.pool.insert("SV_RequestFile", REQUEST_FILE);
    content.truth.pool.insert("CL_ReceiveFile", RECEIVE_FILE);
    let mut f = Fight::with(content);
    let (uid, _) = give(&mut f.h, 1, SHIRT, 1);
    let storage = item(&f, uid).instance_data.unwrap().sub_entity.0;
    f.wait(0.6);
    (f, uid, storage)
}

fn item(f: &Fight, uid: u64) -> Item {
    f.h.sim.world().get::<PlayerInventory>(player(&f.h, 1)).unwrap().containers.item(uid).unwrap().clone()
}

fn condition(f: &Fight, uid: u64) -> f32 {
    item(f, uid).condition.unwrap().0
}

/// Paints and returns what A then gets of the storage: crc and painter.
fn paint(f: &mut Fight, storage: u64, png: &[u8]) -> Option<(u32, u64)> {
    let mut out = call(f, storage, UPDATE, sized(png));
    out.extend(f.wait(0.6));
    let painted = |p| match p {
        Packet::Entities(e) if super::building::id_of(&e.entity) == storage => e.entity.painted_item.map(|p| (p.image_crc, p.edited_by)),
        _ => None,
    };
    packets(&out, 1).into_iter().filter_map(painted).next_back()
}

fn stored(f: &mut Fight, storage: u64, crc: u32) -> Option<Vec<u8>> {
    let w = f.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(storage)];
    file_storage::get(w, e, crc, Kind::Png as u8, 0).map(|d| d.to_vec())
}

#[test]
fn a_painted_shirt_keeps_its_picture_and_sends_it_to_who_asks() {
    let (mut f, uid, storage) = with_shirt();
    let picture = crc(PNG, Kind::Png);
    let me = crate::deployable::ctx::userid(f.h.sim.world(), player(&f.h, 1));
    let e = f.h.sim.world().resource::<NetIndex>().0[&NetId(storage)];
    assert_eq!(crate::entity::state_port::owner_id(f.h.sim.world(), e), me);
    assert_eq!(paint(&mut f, storage, PNG), Some((picture, me)));
    assert_eq!(condition(&f, uid), 99.75);
    assert_eq!(paint(&mut f, storage, PNG), Some((picture, me)));
    assert_eq!(condition(&f, uid), 99.75, "the same picture again is free");

    let ask = [&picture.to_le_bytes()[..], &[Kind::Png as u8], &RECEIVE_FILE.to_le_bytes()].concat();
    let out = f.h.send(1, super::metabolism_fixture::rpc(storage, REQUEST_FILE, ask));
    let file = |p| match p {
        Packet::RpcMessage(r) if r.name_id == RECEIVE_FILE => Some(r.args),
        _ => None,
    };
    let files: Vec<_> = packets(&out, 1).into_iter().filter_map(file).collect();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0][8..8 + PNG.len()], *PNG);

    assert_eq!(paint(&mut f, storage, &[]), Some((0, me)), "wiped, the last painter stays");
    assert_eq!(condition(&f, uid), 99.75);
    assert_eq!(stored(&mut f, storage, picture), None);
}

#[test]
fn only_its_carrier_paints_it_and_not_while_it_is_worn() {
    let (mut f, uid, storage) = with_shirt();
    let mut wide = PNG.to_vec();
    wide[18] = 3; // 769 wide
    assert_eq!(paint(&mut f, storage, &wide), None);

    let decls = crate::rpc_surface::by_id();
    let name = *decls.iter().find(|(_, d)| d.iter().any(|d| d.key == UPDATE)).unwrap().0;
    f.h.send(2, super::metabolism_fixture::rpc(storage, name, sized(PNG)));
    f.wait(0.6);
    assert_eq!(stored(&mut f, storage, crc(PNG, Kind::Png)), None, "another player's");

    let me = player(&f.h, 1);
    let mut inv = f.h.sim.world_mut().get_mut::<PlayerInventory>(me).unwrap();
    let from = inv.containers.0.iter_mut().find(|c| c.items.iter().any(|i| i.uid == uid)).unwrap();
    let shirt = from.remove(uid).unwrap();
    inv.containers.0[WEAR].items.push(shirt);
    assert_eq!(paint(&mut f, storage, PNG), None, "worn");
    assert_eq!(condition(&f, uid), 100.0);
}
