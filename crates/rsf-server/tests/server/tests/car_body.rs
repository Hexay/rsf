//! d2 (c) oracle: each vector whose pre records a car body (`rigidBody.PxShapes`) gets its colliders rebuilt from the
//! collider library and compared (`rsf_server::vehicle::car_live`). Report only, never fails:
//! `cargo test --profile sim -p rsf-server --test server car_body_oracle -- --ignored --nocapture`; `RSF_VECTORS` filters fns,
//! `RSF_VECTORS_COLLIDERS` reads a staged bake, `RSF_CAR_BODY_OUT=<file>` writes one JSON line per car.
#![allow(clippy::unwrap_used)]

use std::io::Write as _;

use rsf_server::vector::ServerPort;
use rsf_vectors::check::load_dir;

#[test]
#[ignore]
fn car_body_oracle() {
    let root = ServerPort::root();
    let filter = std::env::var("RSF_VECTORS").unwrap_or_default();
    let mut all = load_dir(&root.join("data/vectors/server")).unwrap();
    all.retain(|v| v.f.contains(&filter) && v.pre.nodes.iter().any(|n| n.v.contains_key("rigidBody.PxShapes")));
    let port = ServerPort::new(&root);
    let mut out = std::env::var_os("RSF_CAR_BODY_OUT").map(|p| std::fs::File::create(p).unwrap());
    let (mut cars, mut equal, mut mass_equal, mut errors) = (0, 0, 0, 0);
    let (mut vanilla, mut matched) = (0, 0);
    for v in &all {
        let report = match port.check(v, rsf_server::vehicle::car_live::check) {
            Ok(Some(serde_json::Value::Object(r))) => r,
            Ok(_) => continue,
            Err(e) => {
                errors += 1;
                println!("ERROR {} {}: {e}", v.f, v.src);
                continue;
            }
        };
        for (car, r) in report {
            cars += 1;
            equal += usize::from(r["order_equal"] == true);
            mass_equal += usize::from(r["mass"] == "equal");
            vanilla += r["vanilla"].as_u64().unwrap_or(0);
            matched += r["matched"].as_u64().unwrap_or(0);
            let n = |k: &str| r[k].as_array().map_or(0, Vec::len);
            println!(
                "{} {} car {car}: vanilla {} ours {} matched {} ours-only {} vanilla-only {} prefix {} mass {}",
                v.f, v.src, r["vanilla"], r["ours"], r["matched"], n("ours_only"), n("vanilla_only"), r["order_prefix"], r["mass"]
            );
            if let Some(f) = out.as_mut() {
                writeln!(f, "{}", serde_json::json!({"f": v.f, "src": v.src, "car": car, "r": r})).unwrap();
            }
        }
    }
    _ = writeln!(
        std::io::stderr(),
        "car-body: {cars} cars in {} vectors, {matched}/{vanilla} recorded shapes matched, {equal} order-equal, {mass_equal} mass-equal, {errors} errors",
        all.len()
    );
}
