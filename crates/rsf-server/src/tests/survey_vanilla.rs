//! Survey charges against vanilla: data/vectors/SurveyCharge.Explode.jsonl (data/scenarios/survey.txt
//! on the small map) holds each blast's position, clock, `World.Seed/Salt` and the RNG state around
//! it (`rrt` = `realtimeSinceStartup`, the resurvey clock). Ours redraws the cell's deposit, applies the resurvey and crater gates
//! (rsf-deploy `quarry::survey`) and must advance the RNG exactly as vanilla's ore throws did:
//! per piece the aim cone (2), the speed (1), the drop rotation (4) and the spin (4).

use std::collections::HashMap;

use rsf_deploy::quarry::{Deposit, create_from_position, index_from, survey};
use serde_json::Value;

use super::quarry_vanilla::{ROOT, f32_of, world};
use crate::deployable::quarry::LayerEnv;
use crate::rand::unity::UnityRandom;

const DRAWS_PER_PIECE: usize = 11;

fn rng(v: &Value) -> Option<[u32; 4]> {
    let a: Vec<u32> = v.as_array()?.iter().filter_map(|x| x.as_u64().map(|x| x as u32)).collect();
    a.try_into().ok()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and data/vectors/SurveyCharge.Explode.jsonl"]
fn survey_draws_match_vanilla() {
    let (layers, _, ids) = world();
    let item = |n: &str| ids.get(n).copied();
    let env = LayerEnv { layers: Some(&layers), item: &item };
    let text = std::fs::read_to_string(format!("{ROOT}/data/vectors/SurveyCharge.Explode.jsonl")).unwrap();
    let mut vs: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    vs.sort_by_key(|v| v["pre"]["clk"][2].as_u64());
    let mut cells: HashMap<(i32, i32), Deposit> = HashMap::new();
    let mut craters: Vec<[f32; 3]> = Vec::new();
    let mut fails = Vec::new();
    for v in &vs {
        let this = v["ent"].as_u64();
        let node = v["pre"]["nodes"].as_array().and_then(|ns| ns.iter().find(|n| n["id"].as_u64() == this)).unwrap();
        let p: Vec<f32> = node["v"]["transform.position"].as_array().unwrap().iter().filter_map(f32_of).collect();
        let s = &v["pre"]["s"];
        let (seed, salt) = (s["World.Seed"].as_u64().unwrap() as u32, s["World.Salt"].as_u64().unwrap() as u32);
        let now = f32_of(&v["pre"]["rrt"]).unwrap();
        let d = cells.entry(index_from(p[0], p[2])).or_insert_with(|| create_from_position(&env, [p[0], p[1], p[2]], seed, salt));
        let mut pieces = 0;
        if survey::take_survey(d, now) {
            let drops = survey::drops(d);
            let blocked = craters.iter().any(|c| (c[0] - p[0]).hypot(c[2] - p[2]).hypot(c[1] - p[1]) <= 10.0);
            if !blocked {
                pieces = drops.iter().map(|&(_, n)| n as usize).sum();
                if !drops.is_empty() {
                    craters.push([p[0], p[1], p[2]]);
                }
            }
        }
        // post is a diff against pre: no rng = no draws.
        let pre = rng(&v["pre"]["rng"]).unwrap();
        let post = rng(&v["post"]["rng"]).unwrap_or(pre);
        let mut r = UnityRandom::from_state(pre);
        for _ in 0..pieces * DRAWS_PER_PIECE {
            r.next_u32();
        }
        let line = format!("at {p:?} t {now}: {pieces} pieces");
        println!("{line}");
        if r.s != post {
            fails.push(line);
        }
    }
    assert!(!vs.is_empty());
    assert!(fails.is_empty(), "{} of {} blasts drew differently: {fails:#?}", fails.len(), vs.len());
}
