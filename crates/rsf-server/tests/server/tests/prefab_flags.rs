//! A fresh instance starts with its prefab's serialized `BaseEntity.flags`, whatever spawns it; a loaded one keeps its
//! saved flags.

use std::path::Path;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, v3};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, Entity as ProtoEntity};
use serde_json::{Value, json};

use super::damage_fixture::{player, truth_files};
use super::harness::Harness;
use crate::base::flags::{OPEN, RESERVED1, RESERVED4};
use crate::building::spawn::{Builder, spawn_construction};
use crate::deployable::ctx;
use crate::entity::{NetIndex, Networkable};
use crate::math::Vec3;
use crate::sim::Content;
use crate::truth::Prefabs;

const EGG: u32 = 0x7612_0002;

fn egg_content() -> Content {
    let mut files = truth_files();
    let mut prefabs: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    prefabs.push(json!({"prefabID": EGG, "path": "assets/test/rustigeegg_a.deployed.prefab", "type": "RustigeEgg", "flags": RESERVED1,
        "typeChain": ["RustigeEgg", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}));
    files[1] = Value::Array(prefabs).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

#[test]
fn a_loaded_entity_keeps_its_saved_flags() {
    let mut h = Harness::with_content(|_| {}, egg_content());
    let w = h.sim.world_mut();
    let record = |uid: u64, flags: i32| ProtoEntity {
        base_networkable: Some(Box::new(BaseNetworkable { uid: NetworkableId(uid), group: 0, prefab_id: EGG })),
        base_entity: Some(Box::new(BaseEntity { flags, ..Default::default() })),
        ..Default::default()
    };
    let loaded = crate::persist::load::spawn_records(w, &[record(9_000_001, OPEN), record(9_000_002, 0)], &mut |_| {}).unwrap();
    assert_eq!(loaded.iter().map(|&e| ctx::flags(w, e)).collect::<Vec<_>>(), [OPEN, 0]);
    let fresh = crate::entity::spawn::create_entity(w, EGG, Vec3::new(40.0, 10.0, 0.0), Vec3::ZERO).unwrap();
    assert_eq!(ctx::flags(w, fresh), RESERVED1);
}

/// Every truth prefab with flags, through each way it can be made; the table goes to stdout.
#[test]
fn every_flagged_prefab_spawns_with_its_flags() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (truth, placement) = (root.join("out/truth/26139947"), root.join(crate::config::DEFAULT_BUILDING));
    if !truth.join("entities.json").is_file() || !placement.is_file() {
        return eprintln!("skipped: no {} or {}", truth.display(), placement.display());
    }
    let mut content = egg_content();
    content.truth = crate::truth::load(&truth).unwrap();
    (content.building, content.blocks) = crate::building::load::load_both(&truth, Some(&placement), &content.truth).unwrap();
    let mut h = Harness::with_content(|c| c.truth = truth, content);
    h.advance(Duration::from_millis(50));
    h.join(1, 7);
    let p = player(&h, 1);
    let w = h.sim.world_mut();
    let mut flagged: Vec<(String, u32, i32, bool)> =
        w.resource::<Prefabs>().iter().filter(|i| i.flags != 0).map(|i| (i.path.clone(), i.id, i.flags, i.is("HeldEntity"))).collect();
    flagged.sort();
    let mut wrong = Vec::new();
    let mut check = |w: &World, how: &str, e: Entity, path: &str, baked: i32| {
        let got = ctx::flags(w, e);
        println!("{how}\t{path}\t{baked:#x}\t{got:#x}");
        if got & baked != baked {
            wrong.push(format!("{how} {path}: {got:#x}, baked {baked:#x}"));
        }
    };
    for (k, (path, id, baked, held)) in flagged.iter().enumerate() {
        let at = Vec3::new(40.0 + 30.0 * k as f32, 10.0, 0.0);
        if *held {
            let id = crate::entity::held::spawn(w, *id, 0);
            check(w, "item", w.resource::<NetIndex>().0[&id], path, *baked);
            continue;
        }
        let e = crate::entity::spawn::create_entity(w, *id, at, Vec3::ZERO).unwrap();
        check(w, "created", e, path, *baked);
        let Some(c) = w.resource::<crate::building::BuildingDefs>().get(*id) else { continue };
        let by = Builder { planner: p, player: p, userid: 7, item_uid: 0, item_skin: 0, condition: None, instance_data: None };
        let e = spawn_construction(w, &c, v3(at.x, at.y, 60.0), Quat::IDENTITY, &by, None).unwrap();
        check(w, "placed", e, path, *baked);
    }
    let roots: Vec<(String, u32)> = ["tugboat", "travellingvendor", "cupboard.tool.corpse", "desert_dwelling_double_g"]
        .iter()
        .filter_map(|n| {
            let end = format!("/{n}.prefab");
            w.resource::<Prefabs>().iter().find(|i| i.path.to_ascii_lowercase().ends_with(&end)).map(|i| (i.path.clone(), i.id))
        })
        .collect();
    for (k, (root, id)) in roots.iter().enumerate() {
        let before: Vec<Entity> = w.resource::<NetIndex>().0.values().copied().collect();
        crate::entity::spawn::create_entity(w, *id, Vec3::new(40.0 + 60.0 * k as f32, 10.0, 200.0), Vec3::ZERO).unwrap();
        let new: Vec<Entity> = w.resource::<NetIndex>().0.values().copied().filter(|e| !before.contains(e)).collect();
        for e in new {
            let info = w.get::<Networkable>(e).and_then(|n| w.resource::<Prefabs>().get(n.prefab_id)).unwrap();
            if info.flags != 0 && root.ends_with("travellingvendor.prefab") {
                assert_eq!(ctx::flags(w, e) & RESERVED4, 0, "TravellingVendor.OnChildAdded turns its machine's Broadcasting off");
            } else if info.flags != 0 {
                check(w, &format!("with {root}"), e, &info.path, info.flags);
            }
        }
    }
    assert!(wrong.is_empty(), "{} without their prefab's flags:\n{}", wrong.len(), wrong.join("\n"));
}
