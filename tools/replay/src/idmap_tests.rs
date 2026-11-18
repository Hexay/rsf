use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, ParentInfo};
use rsf_proto::generated::unityengine::Vector3;

use super::*;

fn ent(uid: u64, prefab: u32, parent: u64, x: f32) -> ProtoEntity {
    ProtoEntity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(uid), prefab_id: prefab, ..Default::default() })),
        base_entity: Some(Box::new(BaseEntity { pos: Vector3 { x, y: 0.0, z: 0.0 }, ..Default::default() })),
        parent: (parent != 0).then(|| Box::new(ParentInfo { uid: NetworkableId(parent), bone: 0 })),
        ..Default::default()
    }
}

fn scratch(name: &str) -> Result<std::path::PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("replay-idmap-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("idmap.json"))
}

fn read(path: &Path) -> Result<serde_json::Value, String> {
    serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[test]
fn identity_pairs_of_loaded_ids_are_left_out_and_the_first_member_wins() -> Result<(), String> {
    let path = scratch("merge")?;
    let a = IdPairs { net: [(5, 5), (900, 901)].into(), uid: [(7, 7), (950, 950)].into() };
    let b = IdPairs { net: [(900, 902)].into(), uid: BTreeMap::new() };
    let loaded: HashSet<u64> = [5, 7].into();
    let c = write(&path, &[a, b], &loaded, None)?;
    assert_eq!(c, Counts { net: 1, uid: 1, conflicts: 1, from_saves: 0 });
    assert_eq!(read(&path)?, json!({ "identity_for_loaded": true, "net": { "900": 901 }, "uid": { "950": 950 } }));
    Ok(())
}

/// repro r21 (box-open): the two boxes vanilla placed were never networked to the bot, so only
/// the end saves pair them; a lock on one pairs through its parent.
#[test]
fn records_no_client_saw_pair_across_the_end_saves() -> Result<(), String> {
    let path = scratch("saves")?;
    let loaded: HashSet<u64> = [1].into();
    let van = [ent(1, 9, 0, 0.0), ent(540, 7, 0, 10.0), ent(542, 7, 0, 20.0), ent(543, 8, 542, 0.0), ent(600, 7, 0, 50.0)];
    let ours = [ent(1, 9, 0, 0.0), ent(912, 7, 0, 20.5), ent(914, 7, 0, 10.0), ent(915, 8, 912, 0.0), ent(990, 7, 0, 80.0)];
    let c = write(&path, &[IdPairs::default()], &loaded, Some((&van, &ours)))?;
    assert_eq!(c.from_saves, 3);
    assert_eq!(read(&path)?["net"], json!({ "540": 914, "542": 912, "543": 915 }), "600 has nothing within 2 m");
    Ok(())
}

/// hunt-3 s3: bots die on the same spawn point; the nearest corpse was another bot's.
#[test]
fn corpses_pair_only_with_the_same_dead_player() -> Result<(), String> {
    use rsf_proto::generated::protobuf::LootableCorpse;
    let path = scratch("corpses")?;
    let corpse = |uid, x, player_id| ProtoEntity {
        lootable_corpse: Some(Box::new(LootableCorpse { player_id, ..Default::default() })),
        ..ent(uid, 7, 0, x)
    };
    let van = [corpse(540, 0.0, 10), corpse(541, 0.5, 11)];
    let ours = [corpse(910, 0.4, 11), corpse(911, 1.0, 10)];
    write(&path, &[IdPairs::default()], &HashSet::new(), Some((&van, &ours)))?;
    assert_eq!(read(&path)?["net"], json!({ "540": 911, "541": 910 }));
    Ok(())
}

/// hunt-15 s8: one bot's two corpses fell from the origin metres apart; nearest-first crossed them.
#[test]
fn one_players_corpses_pair_in_death_order() -> Result<(), String> {
    use rsf_proto::generated::protobuf::LootableCorpse;
    let path = scratch("corpse-order")?;
    let corpse = |uid, x| ProtoEntity { lootable_corpse: Some(Box::new(LootableCorpse { player_id: 10, ..Default::default() })), ..ent(uid, 7, 0, x) };
    let van = [corpse(32258, 1.9), corpse(32808, 0.3)];
    let ours = [corpse(32258, -0.6), corpse(32807, 1.1)];
    write(&path, &[IdPairs::default()], &HashSet::new(), Some((&van, &ours)))?;
    assert_eq!(read(&path)?["net"], json!({ "32258": 32258, "32808": 32807 }));
    Ok(())
}

/// veh27 r1: a CH47's fireballs burn tens of metres from vanilla's; they pair in spawn order, and
/// one that fell through the world doesn't stop them, and a lone leftover of another prefab stays
/// unpaired.
#[test]
fn a_bursts_pieces_pair_in_spawn_order() -> Result<(), String> {
    let path = scratch("bursts")?;
    let van = [ent(24827, 5, 0, -5.4), ent(24828, 5, 0, 6.4), ent(24829, 5, 0, 9.6), ent(24830, 5, 0, -300.0), ent(600, 7, 0, 50.0)];
    let ours = [ent(23951, 5, 0, 4.2), ent(23952, 5, 0, 18.6), ent(23953, 5, 0, 8.7), ent(23954, 5, 0, 31.3), ent(990, 7, 0, 80.0)];
    write(&path, &[IdPairs::default()], &HashSet::new(), Some((&van, &ours)))?;
    let net = json!({ "24827": 23951, "24828": 23952, "24829": 23953, "24830": 23954 });
    assert_eq!(read(&path)?["net"], net);
    Ok(())
}

/// hunt-9 s8: a corpse's contents and their held entities (no position) reached no client.
#[test]
fn a_paired_corpses_items_pair_by_slot_and_itemid_with_their_held_entities() -> Result<(), String> {
    use rsf_proto::generated::global::{ItemContainerId, ItemId};
    use rsf_proto::generated::protobuf::{HeldEntity, Item, ItemContainer, LootableCorpse, LootableCorpsePrivate};
    let path = scratch("items")?;
    let item = |uid, slot, itemid, held| Item { uid: ItemId(uid), slot, itemid, held_entity: NetworkableId(held), ..Default::default() };
    let corpse = |uid, c, items: Vec<Item>| ProtoEntity {
        lootable_corpse: Some(Box::new(LootableCorpse {
            player_id: 10,
            private_data: Some(Box::new(LootableCorpsePrivate {
                container: vec![ItemContainer { uid: ItemContainerId(c), contents: items, ..Default::default() }],
            })),
            ..Default::default()
        })),
        ..ent(uid, 7, 0, 0.0)
    };
    let held = |uid, item| ProtoEntity { held_entity: Some(Box::new(HeldEntity { item_uid: ItemId(item) })), ..ent(uid, 3, 0, 0.0) };
    let van = [corpse(540, 541, vec![item(530, 0, 5, 531), item(532, 1, 5, 533), item(534, 2, 6, 0)]), held(531, 530), held(533, 532)];
    let ours = [held(890, 891), corpse(910, 911, vec![item(891, 0, 5, 890), item(893, 1, 5, 892), item(895, 2, 7, 0)]), held(892, 893)];
    write(&path, &[IdPairs::default()], &HashSet::new(), Some((&van, &ours)))?;
    let doc = read(&path)?;
    assert_eq!(doc["net"], json!({ "531": 890, "533": 892, "540": 910 }), "held entities by their item, never by position");
    assert_eq!(doc["uid"], json!({ "530": 891, "532": 893, "541": 911 }), "slot 2's itemids differ");
    Ok(())
}

/// hunt-9 s7: a hackable crate's loot no client opened kept vanilla's item uids unpaired.
#[test]
fn storage_contents_of_paired_records_pair_by_slot() -> Result<(), String> {
    use rsf_proto::generated::global::{ItemContainerId, ItemId};
    use rsf_proto::generated::protobuf::{Item, ItemContainer, StorageBox};
    let path = scratch("contents")?;
    let item = |uid, slot, itemid| Item { uid: ItemId(uid), slot, itemid, ..Default::default() };
    let crate_ = |uid, cuid, contents: Vec<Item>| ProtoEntity {
        storage_box: Some(Box::new(StorageBox {
            contents: Some(Box::new(ItemContainer { uid: ItemContainerId(cuid), contents, ..Default::default() })),
        })),
        ..ent(uid, 7, 0, 0.0)
    };
    let van = [crate_(540, 541, vec![item(542, 0, 5), item(543, 1, 6), item(544, 2, 9)])];
    let ours = [crate_(914, 915, vec![item(917, 1, 6), item(916, 0, 5), item(918, 2, 8)])];
    write(&path, &[IdPairs::default()], &HashSet::new(), Some((&van, &ours)))?;
    assert_eq!(read(&path)?["uid"], json!({ "541": 915, "542": 916, "543": 917, "544": 918 }), "crate loot by slot alone");
    Ok(())
}
