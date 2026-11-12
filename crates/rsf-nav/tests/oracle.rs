//! rsf-nav against vanilla's own calls: every `RustNavmesh` query tools/tap NavTap recorded
//! (`RSF_TAP_NAV=1`, trimmed into data/ai-lives/nav.jsonl) re-run on the same navmesh must give the
//! same bits. With a `Save` record (the det start frame's `start.navmesh`) the tile rebuilds and
//! door-flag writes after it are replayed in seq order, so queries see the query-time navmesh.
//! `RSF_NAV_PROBES`, `RSF_NAVMESH`, `RSF_RUSTNATIVE` override the inputs; skipped when one is missing.

use std::collections::BTreeMap;
use std::path::PathBuf;

use base64::Engine;
use rsf_nav::NavMesh;
use rsf_nav::edit::DoorObb;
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

fn int(v: &Map<String, Value>, k: &str) -> i32 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32
}

/// A poly ref's salt (top 16 bits) counts a tile's runtime rebuilds: vanilla's differ from a freshly
/// loaded file's, the tile and poly don't.
const SALT: u64 = 0xFFFF << 48;

/// Vanilla's ref under our salt (a ref no salt makes valid stays as it was).
fn ours_ref(m: &NavMesh, r: u64) -> u64 {
    if r == 0 {
        return 0;
    }
    (1..=0xFFFFu64).map(|s| (r & !SALT) | s << 48).find(|&x| m.is_valid_poly(x)).unwrap_or(r)
}

/// Replays a recorded navmesh change; Some(difference) when ours disagreed with the record.
fn apply(m: &mut NavMesh, name: &str, v: &Map<String, Value>) -> Option<String> {
    match name {
        "AddTile" => {
            let data = base64::engine::general_purpose::STANDARD.decode(v.get("data")?.as_str()?).ok()?;
            m.add_tile(int(v, "tx"), int(v, "ty"), &data);
        }
        "FailTile" => {
            m.remove_tile(int(v, "tx"), int(v, "ty"));
        }
        "SetDoorPolyFlagsForRefs" => {
            let refs: Vec<u64> = v.get("refs")?.as_array()?.iter().filter_map(Value::as_u64).map(|r| ours_ref(m, r)).collect();
            m.set_door_flags_for_refs(&refs, int(v, "state"));
        }
        "SetDoorPolyFlags" => {
            let a = v.get("axis")?.as_array()?;
            let d = DoorObb {
                center: v3(v.get("center"))?,
                half_extents: v3(v.get("halfExtents"))?,
                axis: [f(a.first()?)?, f(a.get(1)?)?],
                state: int(v, "state"),
                area: int(v, "area"),
                owner: v3(v.get("ownerPos"))?,
                owners: v.get("owners")?.as_array()?.iter().filter_map(|x| v3(Some(x))).collect(),
                max_out: int(v, "maxOutRefs").max(0) as usize,
            };
            let (_, refs) = m.set_door_flags(&d);
            let want = int(v, "outRefCount");
            if refs.len() as i32 != want.min(d.max_out as i32) {
                return Some(format!("ours changed {} polys, vanilla {want}", refs.len()));
            }
        }
        _ => {}
    }
    None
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

/// The default navmesh's records, in seq order.
fn records(text: &str) -> Vec<(u64, String, Map<String, Value>)> {
    let mut v: Vec<_> = text
        .lines()
        .filter_map(|line| {
            let mut j: Value = serde_json::from_str(line).ok()?;
            let name = j.get("fn")?.as_str()?.strip_prefix("Rust.Ai.Gen2.Nav.RustNavmesh.")?.to_string();
            let Value::Object(v) = j.get_mut("v")?.take() else { return None };
            // monument navmeshes (oil rigs, labs, dungeons) are built at boot, not in the saved file
            if v.get("nav").and_then(Value::as_str).is_some_and(|n| n != "default") {
                return None;
            }
            Some((j.get("seq").and_then(Value::as_u64).unwrap_or(0), name, v))
        })
        .collect();
    v.sort_by_key(|r| r.0);
    v
}

#[test]
fn oracle() {
    let lib = path("RSF_RUSTNATIVE", "/srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so");
    let nav = path("RSF_NAVMESH", concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/nav/ai-start-26139947.navmesh"));
    let probes = path("RSF_NAV_PROBES", concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai-lives/nav.jsonl"));
    let (Ok(text), true, true) = (std::fs::read_to_string(&probes), lib.exists(), nav.exists()) else {
        println!("skipped: needs {}, {}, {}", probes.display(), lib.display(), nav.display());
        return;
    };
    let mut m = NavMesh::load(&lib, &nav, 4).unwrap_or_else(|e| panic!("{e}"));
    let recs = records(&text);
    let start = recs.iter().find(|r| r.1 == "Save").map_or(0, |r| r.0);
    let mut tally: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut before = 0;
    for (seq, name, v) in &recs {
        if *seq < start {
            before += 1;
            continue;
        }
        let res = match apply(&mut m, name, v) {
            Some(d) => Some(Some(d)),
            None => check(&m, name, v),
        };
        let t = tally.entry(name.clone()).or_default();
        t.0 += 1;
        if let Some(Some(d)) = res {
            t.1 += 1;
            if t.1 <= 3 || std::env::var_os("RSF_NAV_ALL").is_some() {
                println!("FAIL {name} #{seq}: {d}");
            }
        }
    }
    let fails: usize = tally.values().map(|t| t.1).sum();
    println!("{before} records before the start save skipped");
    for (k, (n, bad)) in &tally {
        println!("{k}: {n} calls, {bad} differ");
    }
    assert!(!tally.is_empty(), "no navmesh calls in {}", probes.display());
    assert_eq!(fails, 0, "calls differ");
}
