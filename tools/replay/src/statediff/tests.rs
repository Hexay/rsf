use std::path::Path;

use rsf_proto::Message;
use rsf_proto::generated::global::{ItemContainerId, ItemId, NetworkableId};
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, Entity, Item, ItemContainer, ParentInfo, StorageBox};

use super::allow::Allow;
use super::diff::{EXTRA, MISSING, Report, report, ulps};
use super::ids::{IdMap, Loaded, Pairs, Record, pair};
use super::tree::{IdKind, Schema, Val, group_path};

type R<T = ()> = Result<T, String>;

fn schema() -> R<Schema> {
    Schema::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(super::DEFAULT_SCHEMA))
}

fn entity(uid: u64, prefab: u32, x: f32, parent: u64) -> Entity {
    Entity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(uid), prefab_id: prefab, ..Default::default() })),
        base_entity: Some(Box::new(BaseEntity { pos: rsf_proto::generated::unityengine::Vector3 { x, y: 1.0, z: 2.0 }, ..Default::default() })),
        parent: (parent != 0).then(|| Box::new(ParentInfo { uid: NetworkableId(parent), bone: 0 })),
        ..Default::default()
    }
}

fn with_items(mut e: Entity, items: &[(u64, i32, i32)]) -> Entity {
    let contents = items.iter().map(|&(uid, slot, amount)| Item { uid: ItemId(uid), itemid: 69, slot, amount, ..Default::default() }).collect();
    e.storage_box = Some(Box::new(StorageBox { contents: Some(Box::new(ItemContainer { uid: ItemContainerId(7), slots: 6, contents, ..Default::default() })) }));
    e
}

fn recs(s: &Schema, w: &[Entity]) -> R<Vec<Record>> {
    w.iter()
        .map(|e| {
            let n = e.base_networkable.as_deref().ok_or("no baseNetworkable")?;
            let bytes = e.to_bytes().map_err(|err| err.to_string())?;
            Ok(Record { uid: n.uid.0, prefab: n.prefab_id, leaves: s.leaves(super::ENTITY, &bytes)? })
        })
        .collect()
}

fn name(p: u32) -> String {
    format!("p{p}")
}

fn run(van: &[Entity], ours: &[Entity], ids: &IdMap, allow: &str) -> R<Report> {
    let s = schema()?;
    Ok(report(&recs(&s, van)?, &recs(&s, ours)?, ids, &Allow::parse(allow)?, &name))
}

#[test]
fn leaves_carry_csharp_names_typed_ids_float_bits_and_items_by_slot() -> R {
    let s = schema()?;
    let r = recs(&s, &[with_items(entity(5, 9, 0.5, 4), &[(11, 3, 20), (12, 0, 1)])])?;
    let l = &r[0].leaves;
    assert_eq!(l["baseNetworkable.uid"], Val::Id(IdKind::Net, 5));
    assert_eq!(l["parent.uid"], Val::Id(IdKind::Net, 4));
    assert_eq!(l["baseEntity.pos.x"], Val::F32(0.5f32.to_bits()));
    assert_eq!(l["storageBox.contents.UID"], Val::Id(IdKind::Container, 7));
    assert_eq!(l["storageBox.contents.contents[@3].amount"], Val::I(20));
    assert_eq!(l["storageBox.contents.contents[@0].UID"], Val::Id(IdKind::Item, 12));
    assert_eq!(group_path("storageBox.contents.contents[@3].amount"), "storageBox.contents.contents[].amount");
    Ok(())
}

#[test]
fn identical_saves_have_no_differences() -> R {
    let w = [with_items(entity(5, 9, 0.5, 0), &[(11, 1, 2)]), entity(6, 9, 1.0, 5)];
    let r = run(&w, &w, &IdMap::identity(None), "")?;
    assert_eq!((r.totals.paired, r.totals.equal, r.totals.differences), (2, 2, 0));
    Ok(())
}

#[test]
fn float_differences_report_ulps_and_the_allow_list_can_bound_them() -> R {
    let next = f32::from_bits(0.5f32.to_bits() + 1);
    assert_eq!(ulps(&Val::F32(0.0f32.to_bits()), &Val::F32((-0.0f32).to_bits())), Some(0));
    let r = run(&[entity(5, 9, 0.5, 0)], &[entity(5, 9, next, 0)], &IdMap::identity(None), "")?;
    let g = &r.groups[0];
    assert_eq!((g.prefab.as_str(), g.path.as_str(), g.count, g.max_ulps), ("p9", "baseEntity.pos.x", 1, Some(1)));
    let allow = "[[allow]]\npath = \"baseEntity.pos.*\"\nulps = 1\nreason = \"test\"\n";
    let r = run(&[entity(5, 9, 0.5, 0)], &[entity(5, 9, next, 0)], &IdMap::identity(None), allow)?;
    assert_eq!((r.totals.differences, r.totals.allowed, r.totals.equal), (0, 1, 1));
    let r = run(&[entity(5, 9, 0.5, 0)], &[entity(5, 9, 0.75, 0)], &IdMap::identity(None), allow)?;
    assert_eq!(r.totals.differences, 1, "beyond the bound");
    Ok(())
}

/// Vanilla's window-created 900 (parented to created 901, holding item 50) is ours' 1200/1201/80;
/// loaded 5 keeps its id; a fresh id both sides happened to use for different prefabs is not a pair.
#[test]
fn created_entities_pair_through_the_idmap_and_inner_ids_are_translated() -> R {
    let s = schema()?;
    let start = recs(&s, &[with_items(entity(5, 9, 0.0, 0), &[(11, 0, 1)])])?;
    let json = r#"{"net": {"900": 1200, "901": 1201}, "uid": {"50": 80}, "identity_for_loaded": true}"#;
    let p = std::env::temp_dir().join(format!("statediff-idmap-{}.json", std::process::id()));
    std::fs::write(&p, json).map_err(|e| e.to_string())?;
    let ids = IdMap::load(&p, Some(Loaded::of(&start)));
    _ = std::fs::remove_file(&p);
    let ids = ids?;
    assert_eq!((ids.get(IdKind::Net, 5), ids.get(IdKind::Net, 1300), ids.get(IdKind::Item, 11)), (Some(5), None, Some(11)));
    let van = [
        with_items(entity(5, 9, 0.0, 0), &[(11, 0, 1)]),
        with_items(entity(900, 3, 1.0, 901), &[(50, 2, 4)]),
        entity(901, 4, 0.0, 0),
        entity(1300, 6, 0.0, 0),
    ];
    let ours = [
        with_items(entity(5, 9, 0.0, 0), &[(11, 0, 1)]),
        entity(1201, 4, 0.0, 0),
        with_items(entity(1200, 3, 1.0, 1201), &[(80, 2, 4)]),
        entity(1300, 7, 0.0, 0),
    ];
    let pairs = pair(&recs(&s, &van)?, &recs(&s, &ours)?, &ids);
    assert_eq!(pairs, Pairs { pairs: vec![(0, 0), (1, 2), (2, 1)], missing: vec![3], extra: vec![3] });
    let r = run(&van, &ours, &ids, "")?;
    let paths: Vec<_> = r.groups.iter().map(|g| (g.prefab.as_str(), g.path.as_str(), g.count)).collect();
    assert_eq!(paths, [("p6", MISSING, 1), ("p7", EXTRA, 1)]);
    assert_eq!(r.totals.equal, 3);
    let allow = "[[allow]]\nprefab = \"p6\"\npath = \"<missing>\"\nreason = \"test\"\n";
    assert_eq!(run(&van, &ours, &ids, allow)?.totals.differences, 1);
    let (v, o) = (recs(&s, &van)?, recs(&s, &ours)?);
    let one = super::diff::show(&v, &o, &ids, &name, "1300");
    assert!(one.starts_with("== show vanilla only 1300 (p6)\n") && one.contains("  baseEntity.pos.y: 1.0"), "{one}");
    assert_eq!(super::diff::show(&v, &o, &ids, &name, "p7"), "== ours only 1300 (4 leaves; --show ours:1300)\n");
    Ok(())
}

/// A fresh id the map names on neither side pairs with ours' same id, prefab and place; one the map
/// gave to another vanilla entity (902, gone by the end) or 5 m away (1500) does not.
#[test]
fn an_unmapped_fresh_id_pairs_with_the_same_id_and_prefab() -> R {
    let s = schema()?;
    let p = std::env::temp_dir().join(format!("statediff-idmap-fresh-{}.json", std::process::id()));
    std::fs::write(&p, r#"{"net": {"902": 1202}}"#).map_err(|e| e.to_string())?;
    let ids = IdMap::load(&p, Some(Loaded::default()));
    _ = std::fs::remove_file(&p);
    let ids = ids?;
    let van = [entity(1400, 8, 0.0, 0), entity(1202, 5, 0.0, 0), entity(1500, 8, 0.0, 0)];
    let ours = [entity(1202, 5, 0.0, 0), entity(1400, 8, 0.5, 0), entity(1500, 8, 5.0, 0)];
    let pairs = pair(&recs(&s, &van)?, &recs(&s, &ours)?, &ids);
    assert_eq!(pairs, Pairs { pairs: vec![(0, 1)], missing: vec![1, 2], extra: vec![0, 2] });
    Ok(())
}

#[test]
fn a_root_entry_allows_only_records_under_that_root() -> R {
    let van = [entity(1, 3, 1.0, 2), entity(2, 4, 0.0, 6), entity(6, 4, 0.0, 0), entity(5, 3, 1.0, 0)];
    let ours = [entity(1, 3, 2.0, 2), entity(2, 4, 0.0, 6), entity(6, 4, 0.0, 0), entity(5, 3, 2.0, 0)];
    let allow = "[[allow]]\nroot = \"p4\"\npath = \"baseEntity.pos.*\"\nreason = \"test\"\n";
    let r = run(&van, &ours, &IdMap::identity(None), allow)?;
    assert_eq!((r.totals.differences, r.totals.allowed), (1, 1));
    assert_eq!(r.groups[0].examples[0].vanilla_id, Some(5));
    Ok(())
}

#[test]
fn an_item_amount_is_a_field_difference_with_both_values() -> R {
    let van = [with_items(entity(5, 9, 0.0, 0), &[(11, 0, 10)])];
    let ours = [with_items(entity(5, 9, 0.0, 0), &[(11, 0, 9)])];
    let r = run(&van, &ours, &IdMap::identity(None), "")?;
    let g = &r.groups[0];
    assert_eq!((g.path.as_str(), g.examples[0].vanilla.as_deref(), g.examples[0].ours.as_deref()), ("storageBox.contents.contents[].amount", Some("10"), Some("9")));
    assert!(r.text(5).contains("1× p9 storageBox.contents.contents[].amount"));
    assert!(Allow::parse("[[allow]]\npath = \"x\"\nreason = \" \"\n").is_err());
    Ok(())
}

#[test]
fn ab_ids_go_through_vanilla() -> R {
    let dir = std::env::temp_dir().join(format!("statediff-ab-{}", std::process::id()));
    let (a, b) = (dir.join("a"), dir.join("b"));
    for (d, m) in [(&a, r#"{"net":{"500":900,"501":901},"uid":{"70":80}}"#), (&b, r#"{"net":{"500":950},"uid":{"70":85}}"#)] {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        std::fs::write(d.join(super::IDMAP), m).map_err(|e| e.to_string())?;
    }
    let ids = super::ab_ids(&a, &b)?;
    _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ids.get(IdKind::Net, 900), Some(950));
    assert_eq!(ids.get(IdKind::Item, 80), Some(85));
    assert_eq!(ids.get(IdKind::Net, 12), Some(12), "loaded ids keep theirs");
    assert_eq!(ids.net.get(&901), None, "B never made vanilla's 501");
    Ok(())
}

/// The identity check (`--roundtrip`) on a pinned window: our boot on its `window.sav`, saved at
/// once, equals it, allow-listed differences aside. A window whose files are absent is skipped.
fn saved_at_once_is_identical(w: &str) -> R {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().map_err(|e| e.to_string())?;
    // Gotcha: the server's data defaults (out/truth, out/physics …) are cwd-relative.
    std::env::set_current_dir(&root).map_err(|e| e.to_string())?;
    let names = capdiff::names::Names::load(&format!("{}/stringpool.json", rsf_server::config::DEFAULT_TRUTH));
    let dir = root.join("out/regress").join(w);
    let (sav, map) = (dir.join("window.sav"), dir.join("proceduralmap.2000.2026.289.map"));
    let (Ok(names), true) = (names.as_ref(), sav.exists() && map.exists()) else {
        eprintln!("skipped {w}: out/regress/{w} or the truth dump absent");
        return Ok(());
    };
    let (reference, ours) = super::roundtrip::save(&sav, map.to_str(), None, &root.join("out/statediff/test").join(w))?;
    let inputs = super::Inputs {
        vanilla: &reference,
        ours: &ours,
        idmap: None,
        start: None,
        allow: Path::new(super::ALLOW),
        schema: Path::new(super::DEFAULT_SCHEMA),
        names,
        show: None,
        ab: None,
    };
    let r = super::compare(&inputs)?;
    assert_eq!(r.totals.differences, 0, "{w}\n{}", r.text(20));
    Ok(())
}

// one test per window: libtest runs them in parallel
#[test]
fn a_loaded_window_saved_at_once_is_identical_s1() -> R {
    saved_at_once_is_identical("siege-wire-s1")
}

#[test]
fn a_loaded_window_saved_at_once_is_identical_s4() -> R {
    saved_at_once_is_identical("siege-wire-s4")
}
