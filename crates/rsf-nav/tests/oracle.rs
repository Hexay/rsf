//! rsf-nav against vanilla's own calls: every `RustNavmesh` query tools/tap NavTap recorded
//! (`RSF_TAP_NAV=1`, trimmed into data/ai-lives/nav.jsonl) re-run on the same navmesh must give the
//! same bits. `RSF_NAV_PROBES`, `RSF_NAVMESH`, `RSF_RUSTNATIVE` override the inputs; skipped when
//! one is missing.

use std::collections::BTreeMap;
use std::path::PathBuf;

use rsf_nav::NavMesh;
use serde_json::{Map, Value};

fn path(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var).map_or_else(|| default.into(), Into::into)
}

fn f(v: &Value) -> Option<f32> {
    let s = v.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(s, 16).ok().map(f32::from_bits)
}

fn v3(v: Option<&Value>) -> Option<[f32; 3]> {
    let a = v?.as_array()?;
    Some([f(a.first()?)?, f(a.get(1)?)?, f(a.get(2)?)?])
}

fn bits(p: [f32; 3]) -> [u32; 3] {
    p.map(f32::to_bits)
}

fn list(v: Option<&Value>) -> Option<Vec<[u32; 3]>> {
    v?.as_array()?.iter().map(|x| v3(Some(x)).map(bits)).collect()
}

/// A poly ref's salt (top 16 bits) counts a tile's runtime rebuilds: vanilla's differ from a freshly
/// loaded file's, the tile and poly don't.
const SALT: u64 = 0xFFFF << 48;

/// Calls landing in tiles vanilla rebuilt between the query and the end-of-run save (clustered in
/// time, other polys/heights): the file is not the query-time navmesh. Lower it, never raise it.
const DRIFT: usize = 51;

/// Vanilla's input ref under our salt (a ref no salt makes valid stays as it was).
fn ours_ref(m: &NavMesh, r: u64) -> u64 {
    if r == 0 {
        return 0;
    }
    (1..=0xFFFFu64).map(|s| (r & !SALT) | s << 48).find(|&x| m.is_valid_poly(x)).unwrap_or(r)
}

/// The difference, if any.
fn check(m: &NavMesh, name: &str, v: &Map<String, Value>) -> Option<Option<String>> {
    let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    let u = |k: &str| {
        let r = v.get(k).and_then(Value::as_u64);
        if k == "startRef" { r.map(|r| ours_ref(m, r)) } else { r.map(|r| r & !SALT) }
    };
    let fl = |k: &str| v.get(k).and_then(f);
    let ret = v.get("ret").and_then(Value::as_bool)?;
    let diff = match name {
        "SamplePositionPoly" => {
            let got = m.sample_position(v3(v.get("position"))?, v3(v.get("extents"))?, b("includeGatedDoorPolys"), b("allowNpcDoors"));
            let got = got.map(|(p, r)| (bits(p), r & !SALT));
            let want = ret.then(|| (bits(v3(v.get("hit")).unwrap_or_default()), u("poly").unwrap_or(0)));
            (got != want).then(|| format!("ours {got:?} vanilla {want:?}"))
        }
        "FindDonutPointsInCircle" => {
            let mut r = u("startRef")?;
            let n = u("count")? as usize;
            let pts = m.donut_points(&mut r, v3(v.get("center"))?, fl("maxRadius")?, fl("minRadius")?, fl("angleOffset")?, n, b("allowNpcDoors"));
            let got: Vec<[u32; 3]> = pts.into_iter().map(bits).collect();
            let r = r & !SALT;
            let want = list(v.get("points")).unwrap_or_default();
            let same = (!got.is_empty()) == ret && got == want && u("outRef") == Some(r);
            (!same).then(|| format!("ours {got:?} ref {r}, vanilla {want:?} ref {:?}", u("outRef")))
        }
        "CalculatePath" => {
            let mut r = u("startRef")?;
            let p = m.calculate_path(&mut r, v3(v.get("start"))?, v3(v.get("end"))?, b("allowNpcDoors"));
            let got = p.as_ref().map(|p| (p.corners.iter().copied().map(bits).collect::<Vec<_>>(), u64::from(p.partial)));
            let r = r & !SALT;
            let want = ret.then(|| (list(v.get("corners")).unwrap_or_default(), u("status").unwrap_or(9)));
            (got != want || u("outRef") != Some(r)).then(|| format!("ours {got:?} ref {r}, vanilla {want:?} ref {:?}", u("outRef")))
        }
        "Raycast" => {
            let mut r = u("startRef")?;
            let h = m.raycast(&mut r, v3(v.get("start"))?, v3(v.get("end"))?, b("allowNpcDoors"));
            let got = (h.hit, Some(bits(h.position)), Some(bits(h.normal)), r & !SALT);
            let want = (ret, v3(v.get("hit")).map(bits), v3(v.get("normal")).map(bits), u("outRef").unwrap_or(0));
            (got != want).then(|| format!("ours {got:?} vanilla {want:?}"))
        }
        _ => return None,
    };
    Some(diff)
}

#[test]
fn oracle() {
    let lib = path("RSF_RUSTNATIVE", "/srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so");
    let nav = path("RSF_NAVMESH", "/srv/agents/work/rf-ai/out/nav/proceduralmap.1000.12345.289.navmesh");
    let probes = path("RSF_NAV_PROBES", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai-lives/nav.jsonl"));
    let (Ok(text), true, true) = (std::fs::read_to_string(&probes), lib.exists(), nav.exists()) else {
        println!("skipped: needs {}, {}, {}", probes.display(), lib.display(), nav.display());
        return;
    };
    let m = NavMesh::load(&lib, &nav, 4).unwrap_or_else(|e| panic!("{e}"));
    let mut tally: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for line in text.lines() {
        let Ok(j) = serde_json::from_str::<Value>(line) else { continue };
        let Some(name) = j.get("fn").and_then(Value::as_str).and_then(|s| s.strip_prefix("Rust.Ai.Gen2.Nav.RustNavmesh.")) else { continue };
        let Some(v) = j.get("v").and_then(Value::as_object) else { continue };
        // monument navmeshes (oil rigs, labs, dungeons) are built at boot, not in the saved file
        if v.get("nav").and_then(Value::as_str).is_some_and(|n| n != "default") {
            continue;
        }
        let Some(res) = check(&m, name, v) else { continue };
        let t = tally.entry(name.into()).or_default();
        t.0 += 1;
        if let Some(d) = res {
            t.1 += 1;
            if t.1 <= 3 || std::env::var_os("RSF_NAV_ALL").is_some() {
                println!("FAIL {name} #{}: {d}", j.get("seq").and_then(Value::as_u64).unwrap_or(0));
            }
        }
    }
    let fails: usize = tally.values().map(|t| t.1).sum();
    for (k, (n, bad)) in &tally {
        println!("{k}: {n} calls, {bad} differ");
    }
    assert!(!tally.is_empty(), "no navmesh calls in {}", probes.display());
    assert!(fails <= DRIFT, "{fails} calls differ, ratchet {DRIFT}");
}
