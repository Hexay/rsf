use serde_json::Value;

fn read(name: &str) -> Value {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(rsf_server::config::DEFAULT_TRUTH);
    serde_json::from_str(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap()
}

/// carbodies.json `rigidbodyMass` is components.json's root Rigidbody `mass` (docs/truth/TRUTH-EXTRACTOR.md).
#[test]
#[ignore = "needs out/truth/26139947 carbodies.json + components.json"]
fn chassis_mass_matches_root_rigidbody() {
    let (bodies, comps) = (read("carbodies.json"), read("components.json"));
    let root_mass = |path: &str| {
        let p = comps["prefabs"].as_array()?.iter().find(|p| p["path"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(path)))?;
        let rb = p["components"].as_array()?.iter().find(|c| c["$type"] == "Rigidbody" && c["$path"] == "")?;
        rb["mass"].as_str().map(str::to_owned)
    };
    let mut checked = 0;
    for (path, rec) in bodies.as_object().unwrap() {
        let Some(mass) = rec["rigidbodyMass"].as_str() else { continue };
        assert_eq!(root_mass(path).as_deref(), Some(mass), "{path}");
        checked += 1;
    }
    assert!(checked > 0);
}
