//! `doors` against truth doornav.json: each world gate door's captured `GetBakeVolumes` at radius
//! 0.25 / 0.5, bit for bit, from its prefab's measured gate state and its matrix.
#![allow(clippy::unwrap_used)]

use serde_json::Value;

use super::doors::{Gate, aperture_of, bake_volumes};
use super::params::Bounds;
use super::tile::Mat4;

fn f(v: &Value) -> f32 {
    v.as_f64().unwrap() as f32
}

fn v3(v: &Value) -> [f32; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}

fn bounds(v: &Value) -> Bounds {
    Bounds { center: v3(&v[0]), extents: v3(&v[1]) }
}

#[test]
#[ignore = "needs doornav.json (RSF_DOORNAV, default the npc17 stage)"]
fn bake_volumes_match_vanilla() {
    let path = std::env::var("RSF_DOORNAV").unwrap_or_else(|_| "../../out/truth-stage/npc17/doornav.json".into());
    let d: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut gates = std::collections::HashMap::new();
    for p in d["prefabs"].as_array().unwrap().iter().filter(|p| p["isNavGate"] == true) {
        let slabs = p["leafRestSlabs"].as_array().map(|a| a.iter().map(bounds).collect()).unwrap_or_default();
        let g = Gate { aperture_raw: bounds(&p["apertureRaw"]), aperture: bounds(&p["aperture"]), leaf_slabs: slabs };
        assert_eq!(aperture_of(&g.aperture_raw), g.aperture, "{}", p["path"]);
        gates.insert(p["prefabID"].as_u64().unwrap(), g);
    }
    let (mut checked, mut bad) = (0, 0);
    for door in d["doors"].as_array().unwrap().iter().filter(|x| x["isNavGate"] == true) {
        // the raw aperture is measured per instance through its world matrix: ulps differ by pose
        let mut g: Gate = gates[&door["prefabID"].as_u64().unwrap()].clone();
        g.aperture_raw = bounds(&door["apertureRaw"]);
        g.aperture = aperture_of(&g.aperture_raw);
        let g = &g;
        let m = door["localToWorld"].as_array().unwrap();
        let mut mat: Mat4 = [[0.0; 4]; 4];
        for (i, x) in m.iter().enumerate() {
            mat[i % 4][i / 4] = f(x);
        }
        for (r, vols) in door["bake"].as_object().unwrap() {
            let (ours, _) = bake_volumes(g, &mat, r.parse().unwrap());
            let want = vols.as_array().unwrap();
            checked += 1;
            let same = ours.len() == want.len()
                && ours.iter().zip(want).all(|(o, w)| {
                    let wv: Vec<f32> = w["verts"].as_array().unwrap().iter().map(f).collect();
                    o.area as i64 == w["area"].as_i64().unwrap()
                        && o.hmin == f(&w["hmin"])
                        && o.hmax == f(&w["hmax"])
                        && o.nverts as usize * 3 == wv.len()
                        && o.verts[..wv.len()] == wv[..]
                });
            if !same {
                bad += 1;
                if bad <= 3 {
                    eprintln!("door {} r {r}: ours {:?}\n want {}", door["id"], ours, vols);
                }
            }
        }
    }
    eprintln!("bake volumes: {checked} checked, {bad} differ");
    assert!(checked > 0 && bad == 0);
}
