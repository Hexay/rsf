//! d2 attach-time oracle (research/vehicles/car-sim.md § d2 (d)): every shape in a CarShapesTap history capture
//! (`RSF_TAP_CAR_SHAPES_HISTORY=1`: the car's ` tf`, each shape's ` owner`, owner index ` oi` and ` ochain` frame)
//! rebuilt from truth carbodies.json at the car pose of the dump it first appears in, compared word for word. Report
//! only: `RSF_CAR_HIST=<carshapes.txt> RSF_CARBODIES_JSON=<carbodies.json> cargo test --profile sim -p rsf-server
//! --test server car_attach_oracle -- --ignored --nocapture`.
//! "live": the truth collider car_body_live builds for that collider (owner prefab, index `oi`). "search": every
//! collider of that path and kind, to show live's pick isn't one of several that fit.
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashMap, HashSet};

use rsf_physics::Vec3;
use rsf_physics::library::Trs;
use rsf_server::vehicle::car_body_live::shape_words;
use rsf_server::truth::convex_hulls::ConvexHulls;
use rsf_server::vehicle::conditionals::body_data::{BodyCollider, BodyPrefab, attach_hulls, from_json};

fn f(w: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(w, 16).unwrap())
}

fn hex(w: &str) -> u32 {
    u32::from_str_radix(w, 16).unwrap()
}

fn after<'a>(t: &'a [&'a str], key: &str, n: usize) -> Option<&'a [&'a str]> {
    let i = t.iter().position(|w| *w == key)?;
    t.get(i + 1..i + 1 + n)
}

fn trs(w: &[&str]) -> Trs {
    Trs { position: rsf_physics::v3(f(w[0]), f(w[1]), f(w[2])), rotation: rsf_physics::quat(f(w[3]), f(w[4]), f(w[5]), f(w[6])), scale: Vec3::ONE }
}

/// Every collider of `kind` at a capture path's tail below its innermost prefab (a spawned entity's GameObject is
/// named by its prefab path), in that prefab or, for a chassis-relative path, in any chassis.
fn search<'a>(bodies: &'a HashMap<String, BodyPrefab>, path: &str, kind: u32, car: &str) -> Vec<&'a BodyCollider> {
    let norm = |p: &str| p.replace(' ', "_");
    let (owner, rel) = match path.rsplit_once(".prefab/") {
        Some((o, r)) => (o.rfind("assets/").map(|i| format!("{}.prefab", &o[i..])), r),
        None => (None, path),
    };
    bodies
        .iter()
        .filter(|(k, _)| owner.as_ref().map_or(k.contains("/car_chassis_") || k.as_str() == car, |o| norm(k) == norm(o)))
        .flat_map(|(_, b)| b.colliders.iter())
        .filter(|c| norm(&c.path) == rel && c.shape.kind() == kind)
        .collect()
}

#[test]
#[ignore]
fn car_attach_oracle() {
    let hist = std::fs::read_to_string(std::env::var("RSF_CAR_HIST").unwrap()).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(std::env::var("RSF_CARBODIES_JSON").unwrap()).unwrap()).unwrap();
    let keys: Vec<String> = json.as_object().unwrap().keys().cloned().collect();
    let by_id = from_json(&json, |p| keys.iter().position(|k| k == p).map(|i| i as u32));
    let mut bodies: HashMap<String, BodyPrefab> = by_id.into_iter().map(|(i, b)| (keys[i as usize].clone(), b)).collect();
    if let Ok(p) = std::env::var("RSF_CONVEXHULLS_JSON") {
        attach_hulls(bodies.values_mut(), &ConvexHulls::from_json(&std::fs::read_to_string(p).unwrap()).unwrap());
    }
    let (mut tf, mut seen, mut car_id, mut car_prefab) = (None::<Trs>, HashSet::new(), String::new(), String::new());
    let mut counts: BTreeMap<String, [u32; 2]> = BTreeMap::new();
    let mut rank: HashMap<String, usize> = HashMap::new();
    let mut samples = 0;
    for line in hist.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if !line.starts_with("  s ") {
            tf = after(&t, "tf", 7).map(trs);
            car_prefab = after(&t, "prefab", 1).map_or(String::new(), |w| w[0].to_owned());
            car_id = t.iter().position(|w| *w == "frame").and_then(|i| t.get(i.wrapping_sub(1))).map_or(String::new(), |s| s.to_string());
            continue;
        }
        let (Some(tf), Some(addr), Some(col)) = (tf, t.get(2), after(&t, "col", 2)) else { continue };
        // a shape address comes back for another car, or for another collider after a detach
        if !seen.insert(format!("{car_id} {addr} {}", col[1])) {
            continue;
        }
        let kind = match col[0] {
            "BoxCollider" => 1,
            "SphereCollider" => 2,
            "CapsuleCollider" => 3,
            "MeshCollider" => 4,
            _ => 0,
        };
        let mut bump = |k: String, ok: bool| counts.entry(k).or_default()[usize::from(!ok)] += 1;
        let (Some(owner), Some(oi)) = (after(&t, "owner", 2), after(&t, "oi", 1).and_then(|w| w[0].parse::<usize>().ok())) else { continue };
        let Some(prefab) = bodies.get(owner[0]) else {
            bump(format!("{kind}/no truth"), false);
            continue;
        };
        let Some(live) = prefab.colliders.get(oi) else {
            bump(format!("{kind}/no truth"), false);
            continue;
        };
        let k = rank.entry(owner[1].to_owned()).or_default();
        let want = prefab.colliders[..oi].iter().filter(|c| c.attached()).count();
        if want != *k && samples < 12 {
            samples += 1;
            println!("rank {} {} oi {oi}: live {want}, capture {}", owner[1], col[1], *k);
        }
        bump(format!("{kind}/attach rank"), want == *k);
        *k += 1;
        let n: usize = after(&t, "ochain", 1).unwrap()[0].parse().unwrap();
        let ochain = after(&t, "ochain", 1 + 7 * n).unwrap()[1..].chunks(7).map(trs).collect::<Vec<_>>();
        let build = |c: &BodyCollider| {
            let mut chain = vec![tf];
            chain.extend(ochain.iter().copied());
            chain.extend(c.levels.iter().copied());
            shape_words(c, &chain, &[tf]).ok()
        };
        let rec: Vec<u32> = after(&t, "pose", 7).unwrap().iter().map(|w| hex(w)).collect();
        // a convex mesh records scale, scale rotation, mesh pointer, flags: ours [flags, scale, rotation, hull…]
        let geom_of = |n: usize| -> Vec<u32> {
            let g: Vec<u32> = after(&t, "geom", if kind == 4 { 11 } else { 1 + n }).unwrap()[1..].iter().map(|w| hex(w)).collect();
            if kind == 4 { [&g[9..10], &g[..7]].concat() } else { g }
        };
        let ours_geom = |w: &Vec<u32>| if kind == 4 { w[9..17].to_vec() } else { w[9..].to_vec() };
        let exact = |w: &Vec<u32>| w[2..9] == rec[..] && ours_geom(w) == geom_of(w.len() - 9);
        let Some(ours) = build(live) else {
            println!("unported {} k{kind}", col[1]);
            bump(format!("{kind}/unported"), false);
            continue;
        };
        let geom = geom_of(ours.len() - 9);
        let (pose_ok, geom_ok) = (ours[2..9] == rec[..], ours_geom(&ours) == geom);
        bump(format!("{kind}/live pose"), pose_ok);
        bump(format!("{kind}/live geom"), geom_ok);
        let found = search(&bodies, col[1], kind, &car_prefab);
        bump(format!("{kind}/search unique"), found.len() == 1);
        if found.len() > 1 {
            let fits: Vec<_> = found.iter().filter(|c| build(c).as_ref().is_some_and(exact)).collect();
            let live_fits = fits.iter().any(|c| std::ptr::eq(**c, live));
            bump(format!("{kind}/search: live's among the fits"), live_fits);
            // identical colliders (a chassis' twins in another chassis prefab) fit alike: equal words either way
            let same = fits.iter().all(|c| build(c) == build(live));
            bump(format!("{kind}/search: every fit builds live's words"), live_fits && same);
            bump(format!("{kind}/search: live's is the only fit"), fits.len() == 1 && live_fits);
        }
        if (!pose_ok || !geom_ok) && samples < 12 {
            samples += 1;
            let h = |w: &[u32]| w.iter().map(|x| format!("{x:08x}")).collect::<Vec<_>>().join(" ");
            println!("{} k{kind} {:?}\n  ours {} | {}\n  rec  {} | {}", col[1], live.shape, h(&ours[2..9]), h(&ours[9..]), h(&rec), h(&geom));
        }
    }
    for (k, [ok, bad]) in &counts {
        println!("{k}: {ok} equal, {bad} differ");
    }
}
