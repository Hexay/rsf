//! Every ported IO prefab in truth entities.json builds a node (skipped without the truth dump).

use serde_json::Value;

#[test]
fn ported_prefabs_build_nodes() -> Result<(), serde_json::Error> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947/entities.json");
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
    let all: Vec<Value> = serde_json::from_str(&text)?;
    let (mut ok, mut bad) = (0, Vec::new());
    for e in &all {
        let ty = e["type"].as_str().unwrap_or("");
        if rsf_io::kind::of_type(ty).is_none() {
            continue;
        }
        let fields = e["fields"].as_object().cloned().unwrap_or_default();
        match rsf_io::prefab::node_of_prefab(1, ty, &fields) {
            Some(_) => ok += 1,
            None => bad.push(e["path"].as_str().unwrap_or("").to_owned()),
        }
    }
    assert!(bad.is_empty(), "{ok} built, failed: {bad:?}");
    assert!(ok > 50, "{ok}");
    Ok(())
}
