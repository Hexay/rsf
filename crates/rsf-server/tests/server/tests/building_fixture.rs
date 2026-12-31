//! Placement content for tests without `out/`: data/building_fixture.json is a trimmed copy of
//! the 25675327 dump's building.json and placebake's placement.json for the foundation, wall,
//! doorway, wooden door, workbench and hemp (sockets and Twigs/Wood/Stone grades are the dump's
//! records unchanged; placement.json is trimmed to the mods placement tests read), joined with
//! synthetic entities/items, a sloped terrain and box skin colliders (approximations, not baked:
//! `super::building_physics_fixture`).

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::sim::Content;
use crate::testing::synthetic_truth_files;

pub const FOUNDATION: u32 = 72_949_757;
pub const WALL: u32 = 2_194_854_973;
pub const DOORWAY: u32 = 803_699_375;
pub const DOOR: u32 = 1_343_928_398;
pub const WORKBENCH: u32 = 2_561_955_800;
pub const HEMP: u32 = 3_587_624_038;
pub const PLANNER: u32 = 3_378_931_327;
/// A seat for plugin calls on BaseMountable (no mount data).
pub const CHAIR: u32 = 1_992_774_774;
pub const WOOD: i32 = -151_838_493;

const FIXTURE: &str = include_str!("data/building_fixture.json");
pub const PLANNER_PATH: &str = "assets/prefabs/tools/planner/building_planner.entity.prefab";

fn fixture() -> Value {
    let mut f = serde_json::from_str(FIXTURE).unwrap();
    super::privilege_fixture::merge(&mut f);
    super::base_fixture::merge(&mut f);
    f
}

/// entities.json records for the fixture's prefabs and the planner.
fn entities(f: &Value) -> Vec<Value> {
    let chain = |t: &str| -> Vec<&str> {
        match t {
            "BuildingBlock" => vec![
                "BuildingBlock",
                "StabilityEntity",
                "DecayEntity",
                "BaseCombatEntity",
                "BaseEntity",
            ],
            "Door" => vec![
                "Door",
                "AnimatedBuildingBlock",
                "StabilityEntity",
                "DecayEntity",
                "BaseCombatEntity",
                "BaseEntity",
            ],
            "Workbench" => vec![
                "Workbench",
                "StorageContainer",
                "DecayEntity",
                "BaseCombatEntity",
                "BaseEntity",
            ],
            _ => vec!["GrowableEntity", "BaseCombatEntity", "BaseEntity"],
        }
    };
    let health = |t: &str| match t {
        "Door" => 200.0,
        "Workbench" => 500.0,
        "GrowableEntity" => 100.0,
        _ => 0.0,
    };
    let mut out: Vec<Value> = f["bake"]["prefabs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let t = p["entity"]["type"].as_str().unwrap();
            json!({"prefabID": p["prefabID"], "path": p["path"], "type": t, "typeChain": chain(t),
                   "fields": {"startHealth": health(t), "grounded": p["entity"]["grounded"] == 1}})
        })
        .collect();
    out.push(json!({"prefabID": PLANNER, "path": PLANNER_PATH, "type": "Planner",
                    "typeChain": ["Planner", "HeldEntity", "BaseEntity"], "fields": {"handBone": "r_prop"}}));
    out.push(json!({"prefabID": CHAIR, "path": "assets/prefabs/deployable/chair/chair.deployed.prefab", "type": "BaseChair",
                    "typeChain": ["BaseChair", "BaseMountable", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 100.0}}));
    out
}

/// components.json bounds records.
fn bounds(f: &Value) -> Vec<Value> {
    f["bake"]["prefabs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let b = &p["entity"]["bounds"];
            json!({"prefabID": p["prefabID"], "bounds": {"center": b["m_Center"], "extents": b["m_Extent"]}, "components": []})
        })
        .collect()
}

fn item(id: i64, name: &str, stack: i32, cond: Option<f32>, deploys: Option<&str>) -> Value {
    let mut comps = vec![json!({"$type": "ItemModEntity", "entityPrefab": PLANNER_PATH})];
    if let Some(p) = deploys {
        comps.push(json!({"$type": "ItemModDeployable", "entityPrefab": p}));
    }
    json!({"itemid": id, "shortname": name, "stackable": stack, "flags": "0", "itemType": "Generic",
           "condition": {"enabled": cond.is_some(), "max": cond.unwrap_or(0.0)}, "components": comps})
}

/// Every pooled name placement sends or looks up, with made-up ids.
fn pool(f: &Value) -> HashMap<String, u32> {
    let mut names: Vec<String> = Vec::new();
    for c in f["truth"]["constructions"].as_array().unwrap() {
        names.extend(
            c["sockets"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["socketName"].as_str().unwrap().to_ascii_lowercase()),
        );
        names.extend(
            c["grades"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|g| g["skinObject"].as_str().map(str::to_owned)),
        );
    }
    for p in f["bake"]["prefabs"].as_array().unwrap() {
        if let Some(fx) = p["deployable"]["placeEffect"].as_str() {
            names.push(fx.to_owned());
        }
    }
    names.extend([
        "assets/bundled/prefabs/fx/build/frame_place.prefab".into(),
        "client_onrepairfailedresources".into(),
        "client_reskinresult".into(),
        "doupgradeeffect".into(),
        "refreshskin".into(),
    ]);
    names.extend(super::skin_fixture::names());
    names
        .into_iter()
        .enumerate()
        .map(|(i, n)| (n, 0x7000_0000 + i as u32))
        .collect()
}

/// The synthetic truth files with the fixture's prefabs, items and names added.
fn truth_files(f: &Value, pool: &HashMap<String, u32>) -> Vec<String> {
    let mut files = synthetic_truth_files();
    let mut p: Value = serde_json::from_str(&files[0]).unwrap();
    for (k, v) in pool {
        p["byName"][k] = json!(v);
    }
    files[0] = p.to_string();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.extend(entities(f));
    files[1] = Value::Array(e).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().extend(bounds(f));
    files[2] = c.to_string();
    let mut items: Vec<Value> = serde_json::from_str(&files[3]).unwrap();
    items.retain(|i| i["shortname"] != "seed.hemp");
    let dep = |id: u32| {
        f["bake"]["prefabs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["prefabID"] == id)
            .unwrap()["path"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    items.extend([
        item(1_525_520_776, "building.planner", 1, None, None),
        item(
            1_524_187_186,
            "workbench1",
            1,
            Some(1.0),
            Some(&dep(WORKBENCH)),
        ),
        item(
            1_729_120_840,
            "door.hinged.wood",
            1,
            Some(100.0),
            Some(&dep(DOOR)),
        ),
        item(-237_809_779, "seed.hemp", 50, None, Some(&dep(HEMP))),
    ]);
    files[3] = Value::Array(items).to_string();
    super::privilege_fixture::patch_truth(&mut files);
    super::weapons_fixture::patch_truth(&mut files);
    super::base_fixture::patch_truth(&mut files);
    files
}

/// Test content;`rocks` are World-layer boxes.
pub fn content(rocks: &[([f32; 3], [f32; 3])]) -> Content {
    content_patched(rocks, |_| {})
}

/// [`content`] with `patch` over the truth files.
pub fn content_patched(rocks: &[([f32; 3], [f32; 3])], patch: impl Fn(&mut [String])) -> Content {
    content_from(&fixture(), rocks, patch)
}

/// [`content`] with `patch` over placebake's record of one prefab.
pub fn content_rebaked(path: &str, patch: impl Fn(&mut Value)) -> Content {
    let mut f = fixture();
    let prefabs = f["bake"]["prefabs"].as_array_mut().unwrap();
    patch(prefabs.iter_mut().find(|p| p["path"].as_str().unwrap().ends_with(path)).unwrap());
    content_from(&f, &[], |_| {})
}

fn content_from(f: &Value, rocks: &[([f32; 3], [f32; 3])], patch: impl Fn(&mut [String])) -> Content {
    let pool = pool(f);
    let truth_files = |f: &Value, pool: &HashMap<String, u32>| {
        let mut files = truth_files(f, pool);
        patch(&mut files);
        files
    };
    let truth = crate::truth::parse(&truth_files(f, &pool)).unwrap();
    let src = crate::building::source::BuildingSource::parse(
        &f["truth"].to_string(),
        Some(&f["bake"].to_string()),
    )
    .unwrap();
    let mut building = crate::building::load::defs(&src, &truth.items);
    building.item_deployables =
        crate::building::load::item_deployables(&truth_files(f, &pool)[3], &truth.prefabs)
            .unwrap();
    building.extra = super::base_fixture::extra(&truth.items);
    building.conditional = super::skin_fixture::conditional(&truth.pool);
    let blocks =
        crate::stability::BlockDefs::from_source(&src, &Value::Array(entities(f)).to_string())
            .unwrap();
    Content {
        truth,
        blocks,
        building,
        physics: Some(super::building_physics_fixture::physics(&pool, rocks)),
        ..Default::default()
    }
}

/// A pooled name's fixture id.
pub fn pooled(name: &str) -> u32 {
    pool(&fixture())[&name.to_ascii_lowercase()]
}
