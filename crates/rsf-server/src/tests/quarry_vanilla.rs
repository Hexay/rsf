//! Deployed quarries' deposits against vanilla: data/vectors/MiningQuarry.ServerInit.jsonl
//! (data/scenarios/quarry.txt on the small map) holds each quarry's position, `World.Seed/Salt`
//! and the deposit `ResourceDepositManager.CreateFromPosition` drew; ours redraws it from the
//! map's layers bit for bit. `scan` lists candidate scenario spots.

use std::collections::HashMap;
use std::path::Path;

use rsf_deploy::quarry::{Deposit, create_from_position};
use serde_json::Value;

use crate::deployable::quarry::LayerEnv;
use crate::world::height::HeightMap;
use crate::world::layers::TerrainLayers;

pub(super) const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const RES: &str = "_linkedDeposit._resources.*.";

fn f32_val(f: f32) -> Value {
    Value::String(format!("0x{:08x}", f.to_bits()))
}

pub(super) fn f32_of(v: &Value) -> Option<f32> {
    u32::from_str_radix(v.as_str()?.strip_prefix("0x")?, 16).ok().map(f32::from_bits)
}

pub(super) fn world() -> (TerrainLayers, HeightMap, HashMap<String, i32>) {
    let bytes = std::fs::read(format!("{ROOT}/out/m2-26139947/proceduralmap.1000.12345.289.map")).unwrap();
    let map = rsf_map::parse(&bytes).unwrap();
    let layers = TerrainLayers::from_map(&map).unwrap();
    let height = HeightMap::from_layer(map.world.size, map.layer("height").unwrap()).unwrap();
    let items: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(format!("{ROOT}/out/truth/26139947/items.json")).unwrap()).unwrap();
    let ids = items.iter().filter_map(|i| Some((i["shortname"].as_str()?.to_owned(), i["itemid"].as_i64()? as i32))).collect();
    (layers, height, ids)
}

/// The recorded columns of a deposit (as vanilla's probe encodes them).
fn columns(d: &Deposit) -> Vec<(String, Value)> {
    let col = |f: &dyn Fn(&rsf_deploy::quarry::Entry) -> Value| Value::from(d.entries.iter().map(f).collect::<Vec<_>>());
    vec![
        (format!("{RES}type.itemid"), col(&|e| e.itemid.into())),
        (format!("{RES}efficiency"), col(&|e| f32_val(e.efficiency))),
        (format!("{RES}amount"), col(&|e| e.amount.into())),
        (format!("{RES}startAmount"), col(&|e| e.start_amount.into())),
        (format!("{RES}workNeeded"), col(&|e| f32_val(e.work_needed))),
        (format!("{RES}workDone"), col(&|e| f32_val(e.work_done))),
        (format!("{RES}spawnType"), col(&|e| e.spawn_type.into())),
        (format!("{RES}isLiquid"), col(&|e| e.liquid.into())),
        ("_linkedDeposit.origin".into(), Value::from(d.origin.map(f32_val).to_vec())),
    ]
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and data/vectors/MiningQuarry.ServerInit.jsonl"]
fn deployed_deposits_match_vanilla() {
    let (layers, _, ids) = world();
    let item = |n: &str| ids.get(n).copied();
    let env = LayerEnv { layers: Some(&layers), item: &item };
    let path = format!("{ROOT}/data/vectors/MiningQuarry.ServerInit.jsonl");
    let (mut checked, mut fails) = (0, Vec::new());
    for line in std::fs::read_to_string(Path::new(&path)).unwrap().lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let this = v["ent"].as_u64();
        let node = |snap: &str| v[snap]["nodes"].as_array().and_then(|ns| ns.iter().find(|n| n["id"].as_u64() == this).cloned());
        let (Some(pre), Some(post)) = (node("pre"), node("post")) else { continue };
        if pre["v"]["isStatic"].as_bool() != Some(false) {
            continue;
        }
        let pos: Vec<f32> = pre["v"]["transform.position"].as_array().unwrap().iter().filter_map(f32_of).collect();
        let s = &v["pre"]["s"];
        let (seed, salt) = (s["World.Seed"].as_u64().unwrap() as u32, s["World.Salt"].as_u64().unwrap() as u32);
        let d = create_from_position(&env, [pos[0], pos[1], pos[2]], seed, salt);
        checked += 1;
        for (k, ours) in columns(&d) {
            let want = post["v"].get(&k).or_else(|| pre["v"].get(&k));
            if want != Some(&ours) {
                fails.push(format!("#{} at {pos:?} {k}: vanilla {want:?} ours {ours}", this.unwrap_or(0)));
            }
        }
    }
    println!("deployed deposits: {checked} checked, {} fails", fails.len());
    assert!(checked > 0, "no deployed ServerInit vectors");
    assert!(fails.is_empty(), "{fails:#?}");
}

#[test]
#[ignore = "prints candidate scenario spots on the small map (out/m2-26139947)"]
fn scan() {
    let (layers, height, ids) = world();
    let item = |n: &str| ids.get(n).copied();
    let env = LayerEnv { layers: Some(&layers), item: &item };
    let names: HashMap<i32, &str> = ids.iter().map(|(n, &i)| (i, n.as_str())).collect();
    for z in (-300..=100).step_by(40) {
        for x in (-300..=100).step_by(40) {
            let (x, z) = (x as f32 + 10.0, z as f32 + 10.0);
            let y = height.height(x, z);
            let d = create_from_position(&env, [x, y, z], 12345, 1);
            let what: Vec<&str> = d.entries.iter().map(|e| names.get(&e.itemid).copied().unwrap_or("?")).collect();
            println!("{x} {z} y={y:.1} water={:.1} {what:?}", layers.water_level(x, z));
        }
    }
}
