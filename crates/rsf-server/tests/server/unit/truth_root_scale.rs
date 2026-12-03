use std::collections::HashMap;

use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The colliders bake's prefab root scales equal components.json's `$rootScale` for every prefab,
/// so trigger hosts can take either (`entity::trigger_frame`).
#[test]
#[ignore = "needs truth components.json with $rootScale (RSF_COMPONENTS_JSON) and the colliders bake"]
fn baked_root_scales_match_dump() {
    use rsf_physics::library::{ColliderLibrary, read_stringpool};
    let truth = format!("{ROOT}/{}", crate::config::DEFAULT_TRUTH);
    let path = std::env::var("RSF_COMPONENTS_JSON").unwrap_or_else(|_| format!("{truth}/components.json"));
    let j: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let lib = ColliderLibrary::load(format!("{ROOT}/{}", crate::config::DEFAULT_COLLIDERS).as_ref()).unwrap();
    let pool = read_stringpool(&std::fs::read_to_string(format!("{truth}/stringpool.json")).unwrap()).unwrap();
    let ids: HashMap<String, u32> = pool.into_iter().map(|(id, p)| (p.to_ascii_lowercase(), id)).collect();
    let f = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap() as f32;
    let (mut n, mut drift) = (0, Vec::new());
    for p in j["prefabs"].as_array().unwrap() {
        let path = p["path"].as_str().unwrap();
        let Some(&id) = ids.get(&path.to_ascii_lowercase()) else { continue };
        let s = &p["$rootScale"];
        let dumped = rsf_physics::v3(f(s, "x"), f(s, "y"), f(s, "z"));
        n += 1;
        if lib.root_scale(id) != dumped {
            drift.push((path.to_owned(), lib.root_scale(id), dumped));
        }
    }
    assert!(n > 2000, "only {n} prefabs compared");
    assert!(drift.is_empty(), "{} of {n} prefabs drift: {:?}", drift.len(), &drift[..drift.len().min(20)]);
}
